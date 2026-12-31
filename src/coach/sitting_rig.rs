//! The coach heard on beet's audio rig (`../beet/.agents/skills/audio-rig`)
//! against the live provider: the fixture's `coach.bsx` with
//! its coach a live model on the rig's virtual microphone and speaker and its
//! owner a person, sat in through a page as a terminal sits, the person's
//! side spoken by espeak-ng. The sittings call OpenAI's Realtime and
//! Responses APIs, so the suite is ignored by default and run with
//! `just test-rig`; recordings, transcripts and measurements land in
//! `../beet/.agents/tmp/rig/voice/`.
use crate::prelude::Claim;
use crate::prelude::*;
use beet::prelude::*;

/// The scenarios share the rig's devices and one claim's thread, so they
/// run in turn, each continuing it.
#[ignore = "loads the audio rig's devices, and calls OpenAI's Realtime and Responses APIs"]
#[beet::test(timeout_ms = 3_600_000)]
async fn sitting_rig() {
	PrettyTracing::default().init();
	Secrets::load_env_vars_from(&AudioRig::workspace()).unwrap();
	std::env::var(realtime::RealtimeApi::AUTH_ENV)
		.is_ok()
		.xpect_true();
	let _rig = AudioRig::up(&[]);
	let mut entry = FixtureEntry::coach_over(live_workspace().await).await;
	entry
		.request(Fixture::raise_claim())
		.status()
		.xpect_eq(StatusCode::OK);
	turn_based(&mut entry).await;
	continued_typed(&mut entry).await;
	a_call(&mut entry).await;
}

/// Each template [`live_workspace`] writes loads whole, with no device up and
/// no provider called.
#[beet::test]
async fn the_live_templates_load() {
	let store = live_workspace().await;
	for template in ["templates/CoachSitting.bsx", "templates/CoachCall.bsx"] {
		let source = store.get(&FwdPath::new(template).unwrap()).await.unwrap();
		let mut app = App::new();
		app.add_plugins((BeetPlugins, EvalPlugin));
		BsxParser::spawn_checked(
			app.world_mut(),
			core::str::from_utf8(&source).unwrap(),
		)
		.unwrap();
		app.world_mut()
			.query_once::<(&Actor, &DocMeta)>()
			.into_iter()
			.map(|(actor, meta)| (actor.kind, meta.title.clone().unwrap()))
			.collect::<Vec<_>>()
			.xpect_eq(vec![
				(ActorKind::Agent, "Coach".to_string()),
				(ActorKind::Person, "Owner".to_string()),
			]);
	}
}

/// A turn based sitting by voice, the url's `voice` turning it on: the
/// coach asks aloud and the person answers aloud, then the bar turns voice
/// off, the person types an answer the coach answers typed, and the bar
/// turns it on again, the coach answering the next spoken line aloud on a
/// connection primed with all of it.
async fn turn_based(entry: &mut FixtureEntry) {
	let mut person = SpokenCall::new().await;
	let mut surface = None;
	let heard = Probe::during(Duration::from_secs(240), async {
		surface = Some(entry.sit("per-weekend?voice=true").unwrap());
		replied(entry, "the coach asked aloud").await;
		person
			.say(
				entry.app(),
				"sitting_first",
				"Nobody has paid yet. I only have a guess.",
			)
			.await;
		replied(entry, "the coach answered the spoken line").await;
		entry.press_voice();
		entry.type_post(
			"One trader told me a monthly fee feels like a big commitment.",
		);
		replied(entry, "the coach answered the typed line").await;
		entry.press_voice();
		// the connection opening again
		SpokenCall::pump_for(entry.app(), Duration::from_secs(4)).await;
		person
			.say(entry.app(), "sitting_second", "What should I ask them?")
			.await;
		replied(entry, "the coach answered aloud again").await;
	})
	.await;
	let mut report =
		person.report(entry.app().world_mut(), "coach_turn_based", &heard);
	report.measure(format!(
		"answered {}ms after the last spoken line ended",
		report.answered_after(&heard).as_millis()
	));
	report.save();
	entry.leave(surface.unwrap());
	let posts = Fixture::threads(&entry.store, "coach/per-weekend").await;
	posts.len().xpect_eq(1);
	posts[0]
		.1
		.iter()
		.filter(|post| post.is::<VoiceOpened>() || post.is::<VoiceClosed>())
		.map(|post| post.is::<VoiceOpened>())
		.collect::<Vec<_>>()
		.xpect_eq(vec![true, false, true]);
	// the person's spoken lines are posts by the owner, and the coach spoke
	report.only_the_person_said(&[
		"Nobody has paid yet. I only have a guess.".into(),
		"One trader told me a monthly fee feels like a big commitment.".into(),
		"What should I ask them?".into(),
	]);
	let models =
		Fixture::models(&entry.store, "coach/per-weekend", "coach").await;
	let spoken = models
		.iter()
		.filter(|model| *model == realtime::RealtimeSession::MODEL)
		.count();
	// asked aloud, answered aloud before and after the typed answer
	spoken.xpect_greater_or_equal_to(3);
	(models.len() > spoken).xpect_true();
	report.transcript.is_empty().xpect_false();
}

/// The same thread continued typed, voice never turned on: the coach opens
/// the sitting again and answers what the person types, the spoken posts
/// still in the one stored thread.
async fn continued_typed(entry: &mut FixtureEntry) {
	let surface = entry.sit("per-weekend").unwrap();
	replied(entry, "the coach opened again").await;
	entry.type_post(
		"I asked two traders and both said they would pay per weekend.",
	);
	replied(entry, "the coach answered typed").await;
	entry.leave(surface);
	let threads = Fixture::threads(&entry.store, "coach/per-weekend").await;
	threads.len().xpect_eq(1);
	let posts = &threads[0].1;
	posts
		.iter()
		.any(|post| post.to_string().contains("only have a guess"))
		.xpect_true();
	posts
		.iter()
		.any(|post| post.to_string().contains("both said they would pay"))
		.xpect_true();
}

/// The same thread as a call, both speaking at once, opened by the url's
/// `voice`: the person speaks first and the provider answers for the coach,
/// each line a post, until the person agrees the assignment the coach
/// proposes and the coach writes and says it, which ends the call.
async fn a_call(entry: &mut FixtureEntry) {
	let mut person = SpokenCall::new().await;
	let lines = [
		"Hello coach. I am ready to talk about my pricing.",
		"Two traders paid me one hundred and twenty dollars each for last weekend.",
		"Please write my assignment for this Saturday now.",
		"Yes, I agree to that assignment.",
	];
	let mut surface = None;
	let mut before = None;
	let mut ended = None;
	let heard = Probe::during(Duration::from_secs(180), async {
		surface = Some(entry.sit("per-weekend/call?voice=true").unwrap());
		before = Some(SpokenCall::posts(entry.app().world_mut()).len());
		// the call opening and the provider's session settling
		SpokenCall::pump_for(entry.app(), Duration::from_secs(4)).await;
		for (index, line) in lines.iter().enumerate() {
			person
				.say(entry.app(), &format!("call_{index}"), line)
				.await;
			replied(entry, &format!("the coach answered line {index}")).await;
		}
		ended = pump_while(entry.app(), Duration::from_secs(60), |world| {
			outcome(world).is_none()
		})
		.await
		.then(|| outcome(entry.app().world_mut()))
		.flatten();
	})
	.await;
	let mut report =
		person.report(entry.app().world_mut(), "coach_call", &heard);
	// the call's own posts, after the sittings before it
	report.posts = report.posts.split_off(before.unwrap());
	report.measure(format!("the call ended: {ended:?}"));
	report.save();
	entry.leave(surface.unwrap());
	report.only_the_person_said(
		&lines
			.iter()
			.map(|line| line.to_string())
			.collect::<Vec<_>>(),
	);
	report
		.posts
		.iter()
		.filter(|post| post.is_agent() && post.is_text())
		.count()
		.xpect_greater_or_equal_to(lines.len());
	ended.xpect_eq(Some(Ok(Outcome::PASS)));
	RowTable::<Claim>::new(
		entry.store.with_subfolder(fwd_path!("suites/acme")),
	)
	.get("per-weekend")
	.await
	.unwrap()
	.test
	.is_empty()
	.xpect_false();
}

/// A fresh copy of the workspace, each sitting template's scripted coach
/// a live model on the rig's devices, and the turn based sitting's
/// scripted owner a person.
async fn live_workspace() -> BlobStore {
	let store = Fixture::workspace().await;
	for (template, respond) in [
		("templates/CoachSitting.bsx", ""),
		("templates/CoachCall.bsx", ", respond:Provider"),
	] {
		let path = FwdPath::new(template).unwrap();
		let mut source =
			String::from_utf8(store.get(&path).await.unwrap().to_vec())
				.unwrap();
		// the scripted coach's spread, both its scripts, to its tag's end
		let start = source.find(r#"{(DocMeta{title:"Coach"}, "#).unwrap();
		let end = start + source[start..].find("})}>").unwrap() + 4;
		source.replace_range(
			start..end,
			&format!(
				r#"{{(DocMeta{{title:"Coach"}}, ModelStreamer{{provider:OpenAi}}, RealtimeStreamer{{voice:"marin", microphone:"{}", speaker:"{}"{respond}}})}}>"#,
				AudioRig::MIC,
				AudioRig::SPEAKER,
			),
		);
		let source = source.replace(
			r#"MockPostStreamer{custom_response:"Two traders paid $120 each for last weekend."}"#,
			"UserInput",
		);
		for scripted in ["MockPostStreamer{", "MockRealtime{"] {
			source.contains(scripted).xpect_false();
		}
		store.insert(&path, source).await.unwrap();
	}
	store
}

/// Pump the entry until the coach has replied, its last post a completed
/// text, then until its voice has finished saying it.
async fn replied(entry: &mut FixtureEntry, what: &str) {
	let before = SpokenCall::posts(entry.app().world_mut()).len();
	SpokenCall::pump_until(
		entry.app(),
		what,
		Duration::from_secs(90),
		|posts| posts.len() > before && last_is_reply(posts),
	)
	.await;
	pump_while(entry.app(), Duration::from_secs(60), |world| !quiet(world))
		.await;
	// a breath before anyone speaks again
	SpokenCall::pump_for(entry.app(), Duration::from_millis(800)).await;
}

/// Whether the last of `posts` is a reply of the coach's, said in full.
fn last_is_reply(posts: &[SaidPost]) -> bool {
	posts.last().is_some_and(|post| {
		post.is_agent() && post.is_text() && post.completed()
	})
}

/// Whether no thread's voice is thinking, working, speaking or connecting.
fn quiet(world: &mut World) -> bool {
	world.with_state::<(VoiceQuery, Query<Entity, With<Thread>>), _>(
		|(voice, windows)| {
			windows.iter().all(|window| {
				!matches!(
					voice.activity(window),
					VoiceActivity::Thinking
						| VoiceActivity::Working
						| VoiceActivity::Speaking
						| VoiceActivity::Connecting
						| VoiceActivity::Reconnecting
				)
			})
		},
	)
}

/// What the held sitting ran to, once it has.
fn outcome(world: &mut World) -> Option<Result<Outcome, String>> {
	world
		.query::<&HeldThread>()
		.iter(world)
		.find_map(|held| held.outcome().clone())
}

/// Update `app` in real time while `func` holds, at most `limit`, answering
/// whether it stopped holding.
async fn pump_while(
	app: &mut App,
	limit: Duration,
	mut func: impl FnMut(&mut World) -> bool,
) -> bool {
	let start = Instant::now();
	while start.elapsed() < limit {
		if !func(app.world_mut()) {
			return true;
		}
		app.update();
		time_ext::sleep(Duration::from_millis(2)).await;
	}
	false
}
