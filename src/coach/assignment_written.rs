use crate::prelude::*;
use beet::prelude::*;

/// `<HoldClaim/>`: a coach sitting's first step, holding the claim the
/// sitting is about, the `claim` its window's url captured on the route's
/// path, ie `coach/per-weekend`, and reading the `test` it opens with from
/// the register, before the coach's first turn.
///
/// The sitting is the behavior a `coach/:claim` route holds, its one thread
/// mounting none, since the route's mount names it:
///
/// ```bsx
/// <Thread {Sequence}>
///     ..actors..
///     <Fallback>
///         <Sequence>
///             <HoldClaim/>
///             <Repeat>
///                 <Sequence>
///                     <RepeatWhileFunctionCallOutput><CreateActor name="Coach" kind="Agent" ../></RepeatWhileFunctionCallOutput>
///                     <AssignmentWritten/>
///                     <CreateActor name="Owner" kind="User" {UserInput}/>
///                 </Sequence>
///             </Repeat>
///         </Sequence>
///         <EndWith/>
///     </Fallback>
/// </Thread>
/// ```
///
/// The held claim lands on the window as a [`HeldClaim`], which
/// [`AssignmentWritten`] reads.
///
/// ## Errors
///
/// Errors outside an entered thread, for an entry with no `claim` capture,
/// ie a route path naming none, and for a claim the register lacks.
#[action]
#[derive(Debug, Default, Clone, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn HoldClaim(cx: ActionContext) -> Result<Outcome> {
	let (window, claim) = cx
		.caller
		.with_state::<AncestorQuery<(Entity, &ThreadEntry)>, _>(
			|entity, entries| -> Result<(Entity, SmolStr)> {
				let (window, entry) = entries.get(entity).map_err(|_| {
					bevyhow!("`<HoldClaim/>` runs in an entered thread")
				})?;
				let claim =
					entry.parts().captures().joined("claim").ok_or_else(
						|| {
							bevyhow!(
								"`<HoldClaim/>` reads the `claim` the url its sitting \
							 was entered with captured, ie `coach/<claim id>`"
							)
						},
					)?;
				(window, SmolStr::from(claim)).xok()
			},
		)
		.await??;
	let opened = HeldClaim::test_of(&cx.caller, &claim).await?;
	cx.caller
		.world()
		.entity(window)
		.insert(HeldClaim { claim, opened })
		.await?;
	Outcome::PASS.xok()
}

/// `<AssignmentWritten/>`: a coach sitting's end condition, passing while
/// the claim [`HoldClaim`] holds keeps the `test` it opened with and failing
/// once the coach has written a new one, the assignment that ends every
/// sitting.
///
/// ## Errors
///
/// Errors before a [`HoldClaim`] has run in its window.
#[action]
#[derive(Debug, Default, Clone, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn AssignmentWritten(cx: ActionContext) -> Result<Outcome> {
	match HeldClaim::of(&cx.caller).await?.written(&cx.caller).await? {
		true => Outcome::FAIL,
		false => Outcome::PASS,
	}
	.xok()
}

/// `<AssignmentGiven/>`: a coach call's end, raced against its actors, so
/// a sitting where both speak at once ends where a turn based one does:
/// passing once the coach has written the claim's new `test`, as
/// [`AssignmentWritten`] reads it, and finished its reply, saying it in full
/// before the call hangs up.
///
/// It reads the register once a reply ends, each time the last word
/// ([`ThreadRecords::last_word`]) is a new completed text of an agent and
/// the thread's voice ([`VoiceActivity`]) neither thinks, works nor speaks:
///
/// ```bsx
/// <Thread {Sequence}>
///     ..actors..
///     <HoldClaim/>
///     <Race>
///         <Parallel>
///             <CreateActor name="Coach" kind="Agent" {(ModelStreamer{provider:OpenAi}, RealtimeStreamer{respond:Provider})}/>
///             <CreateActor name="Owner" kind="User" {UserInput}/>
///         </Parallel>
///         <AssignmentGiven/>
///     </Race>
/// </Thread>
/// ```
///
/// ## Errors
///
/// Errors before a [`HoldClaim`] has run in its window.
#[action]
#[derive(Debug, Default, Clone, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn AssignmentGiven(cx: ActionContext) -> Result<Outcome> {
	let held = HeldClaim::of(&cx.caller).await?;
	let mut since = None;
	loop {
		let (signal, replied) = OnceValue::oneshot();
		cx.caller
			.insert(AwaitingReply {
				since,
				signal: Some(signal),
			})
			.await?;
		since = Some(replied.wait().await);
		if held.written(&cx.caller).await? {
			return Outcome::PASS.xok();
		}
	}
}

/// An [`AssignmentGiven`] waiting for the next reply to end, signalled with
/// its id and removed by [`hear_replies`].
#[derive(Component)]
pub(crate) struct AwaitingReply {
	/// The reply last read after, so each is read once.
	since: Option<PostId>,
	signal: Option<OnceValue<PostId>>,
}

/// Signal each [`AwaitingReply`] whose thread's last word is a reply it has
/// not read, once the thread's voice is quiet.
pub(crate) fn hear_replies(
	mut waiting: Populated<(Entity, &mut AwaitingReply)>,
	records: ThreadRecordsQuery,
	voice: VoiceQuery,
	mut commands: Commands,
) {
	for (entity, mut awaiting) in waiting.iter_mut() {
		let Ok(window) = records.thread_entity(entity) else {
			continue;
		};
		let reply = records.records(entity).ok().and_then(|records| {
			records
				.last_word()
				.filter(|post| {
					*post.kind() == PostKind::Text
						&& post.status() == PostStatus::Completed
						&& records
							.actor(post.author())
							.is_ok_and(|actor| actor.kind() == ActorKind::Agent)
				})
				.map(Post::id)
		});
		let quiet = !matches!(
			voice.activity(window),
			VoiceActivity::Thinking
				| VoiceActivity::Working
				| VoiceActivity::Speaking
				| VoiceActivity::Connecting
				| VoiceActivity::Reconnecting
		);
		if let Some(reply) = reply
			&& Some(reply) != awaiting.since
			&& quiet && let Some(signal) = awaiting.signal.take()
		{
			signal.signal(reply);
			commands.entity(entity).try_remove::<AwaitingReply>();
		}
	}
}

/// The claim a coach sitting holds, on its window: its id and the `test` it
/// opened with, written by [`HoldClaim`].
#[derive(Debug, Clone, Component)]
pub struct HeldClaim {
	/// The claim's id.
	pub claim: SmolStr,
	/// Its `test` as the sitting opened.
	pub opened: String,
}

impl HeldClaim {
	/// The claim held in the window above `caller`.
	async fn of(caller: &AsyncEntity) -> Result<Self> {
		caller
			.with_state::<AncestorQuery<&HeldClaim>, _>(|entity, held| {
				held.get(entity).cloned().map_err(|_| {
					bevyhow!("a sitting's end runs after a `<HoldClaim/>`")
				})
			})
			.await?
	}

	/// Whether the claim's `test` is no longer the one it opened with: an
	/// assignment written.
	async fn written(&self, caller: &AsyncEntity) -> Result<bool> {
		Self::test_of(caller, &self.claim)
			.await?
			.xmap(|test| test != self.opened)
			.xok()
	}

	/// The `test` of `claim` in the register of the workspace above
	/// `caller`.
	async fn test_of(caller: &AsyncEntity, claim: &str) -> Result<String> {
		LoadedWorkspace::of(caller)
			.await?
			.claims()
			.into_iter()
			.find(|row| row.id == claim)
			.map(|row| row.test.clone())
			.ok_or_else(|| bevyhow!("the register holds no claim {claim}"))
	}
}

#[cfg(test)]
mod test {
	use crate::prelude::Claim;
	use crate::prelude::*;
	use beet::prelude::*;

	/// What `eval/next` answers of `entry`, as markdown.
	fn next(entry: &mut FixtureEntry) -> String {
		let response = entry.request(
			Request::get("eval/next").with_accept(MediaType::Markdown),
		);
		async_ext::block_on(response.text()).unwrap()
	}

	/// The claim `id` of the register in `store`.
	async fn claim(store: &BlobStore, id: &str) -> Claim {
		RowTable::<Claim>::new(store.with_subfolder(fwd_path!("suites/acme")))
			.get(id)
			.await
			.unwrap()
	}

	/// The sittings stored under the coach's threads about the held claim.
	async fn sittings(store: &BlobStore) -> Vec<Vec<String>> {
		Fixture::sittings(store, "coach/per-weekend").await
	}

	/// How many times the coach joined the thread of `posts`.
	fn coach_joins(posts: &[Post]) -> usize {
		posts
			.iter()
			.filter(|post| {
				SessionOpened::opens(post) && post.author().as_str() == "coach"
			})
			.count()
	}

	/// `coach.bsx` over a fresh copy of the workspace, the held claim
	/// raised.
	async fn coach() -> FixtureEntry {
		FixtureEntry::coach_over(Fixture::workspace().await).await
	}

	/// A whole sitting on `claim`: sat down at, run to its outcome, then
	/// left, its thread flushed to the store.
	fn sitting(
		entry: &mut FixtureEntry,
		claim: &str,
	) -> Result<Outcome, String> {
		sitting_at(entry, claim, claim)
	}

	/// [`sitting`] at `coach/<at>`, ie `per-weekend/call?voice=true`.
	fn sitting_at(
		entry: &mut FixtureEntry,
		claim: &str,
		at: &str,
	) -> Result<Outcome, String> {
		let surface = entry.sit(at)?;
		let outcome = entry.outcome(claim);
		entry.leave(surface);
		outcome
	}

	/// What a whole sitting at `coach/<at>` on the held claim leaves: its
	/// outcome, the register, and its stored thread, the logs left out.
	async fn sat(
		at: &str,
	) -> (Result<Outcome, String>, Vec<Claim>, Vec<String>) {
		let mut entry = coach().await;
		let outcome = sitting_at(&mut entry, "per-weekend", at);
		let mut register = RowTable::<Claim>::new(
			entry.store.with_subfolder(fwd_path!("suites/acme")),
		)
		.all()
		.await
		.unwrap()
		.0;
		register.sort_by(|a, b| a.id.cmp(&b.id));
		let mut sittings = sittings(&entry.store).await;
		sittings.len().xpect_eq(1);
		(outcome, register, sittings.remove(0))
	}

	/// Whether the stored thread about the held claim logs voice turned on,
	/// and every response of its coach was the realtime model's.
	async fn spoken(store: &BlobStore) -> bool {
		let opened = Fixture::threads(store, "coach/per-weekend").await[0]
			.1
			.iter()
			.any(|post| post.kind() == &PostKind::VoiceOpened);
		let models = Fixture::models(store, "coach/per-weekend", "coach").await;
		opened
			&& !models.is_empty()
			&& models
				.iter()
				.all(|model| model == realtime::RealtimeSession::MODEL)
	}

	/// A sitting: it adds a claim, raises the held one's evidence and
	/// writes its assignment, which ends it as a pass, its thread stored
	/// under `coach/per-weekend` and `next` on the claim it added.
	#[beet::test(timeout_ms = 120000)]
	async fn a_sitting_ends_on_its_assignment() {
		let mut entry = coach().await;
		next(&mut entry).xpect_starts_with("## Next: coach per-weekend");
		sitting(&mut entry, "per-weekend").xpect_eq(Ok(Outcome::PASS));
		let held = claim(&entry.store, "per-weekend").await;
		held.evidence.xpect_eq(Evidence::OBSERVED);
		held.status.xpect_eq(ClaimStatus::Testing);
		held.test.xpect_eq(
			"Ask three traders on Saturday to book the next weekend at $120.",
		);
		claim(&entry.store, "traders-return")
			.await
			.evidence
			.xpect_eq(Evidence::ASSERTED);
		let sittings = sittings(&entry.store).await;
		sittings.len().xpect_eq(1);
		// the seed: the procedure naming the claim held, the actions, the
		// register and the claim's row
		let posts = &sittings[0];
		posts[0].as_str().xpect_starts_with(
			"You are the coach of Acme's owner. Hold the claim per-weekend to",
		);
		posts[1]
			.as_str()
			.xpect_starts_with("## acme_biz/actions")
			.xpect_contains("### status-quo");
		posts[2]
			.as_str()
			.xpect_starts_with("## acme/claims\n\n1 row");
		posts[3]
			.as_str()
			.xpect_contains("### per-weekend")
			.xpect_contains("- **evidence**: 0");
		posts
			.last()
			.unwrap()
			.xpect_eq("Your assignment: ask three traders on Saturday to book the next weekend at $120.");
		next(&mut entry).xpect_starts_with("## Next: coach traders-return");
	}

	/// A second sitting on the same claim continues its stored thread, the
	/// coach joining it again.
	#[beet::test(timeout_ms = 120000)]
	async fn a_second_sitting_continues_the_thread() {
		let mut entry = coach().await;
		sitting(&mut entry, "per-weekend").xpect_eq(Ok(Outcome::PASS));
		let surface = entry.sit("per-weekend").unwrap();
		entry.leave(surface);
		let threads = Fixture::threads(&entry.store, "coach/per-weekend").await;
		threads.len().xpect_eq(1);
		coach_joins(&threads[0].1).xpect_eq(2);
	}

	/// A sitting entered with voice on writes what a typed one does: the
	/// coach's calls and replies taken on its connection, the register
	/// and the transcript the same, and the url's `voice` logged as the
	/// owner turning voice on.
	#[beet::test(timeout_ms = 120000)]
	async fn a_spoken_sitting_writes_what_a_typed_one_does() {
		let typed = sat("per-weekend").await;
		let voiced = sat("per-weekend?voice=true").await;
		voiced.0.xpect_eq(Ok(Outcome::PASS));
		voiced.xpect_eq(typed);
		let mut entry = coach().await;
		sitting_at(&mut entry, "per-weekend", "per-weekend?voice=true")
			.unwrap();
		spoken(&entry.store).await.xpect_true();
		let mut entry = coach().await;
		sitting(&mut entry, "per-weekend").unwrap();
		spoken(&entry.store).await.xpect_false();
	}

	/// The same sitting as a call, both speaking at once, writes the same
	/// register, and ends once the coach has written the assignment and
	/// said it, never cutting it short.
	#[beet::test(timeout_ms = 120000)]
	async fn a_call_writes_what_a_typed_sitting_does() {
		let typed = sat("per-weekend").await;
		let mut entry = coach().await;
		sitting_at(&mut entry, "per-weekend", "per-weekend/call?voice=true")
			.unwrap();
		spoken(&entry.store).await.xpect_true();
		let (outcome, register, posts) =
			sat("per-weekend/call?voice=true").await;
		outcome.xpect_eq(Ok(Outcome::PASS));
		register.xpect_eq(typed.1);
		posts
			.iter()
			.any(|post| post == "Two traders paid $120 each for last weekend.")
			.xpect_true();
		posts
			.last()
			.unwrap()
			.xpect_eq("Your assignment: ask three traders on Saturday to book the next weekend at $120.");
	}

	/// Every schema a provider reads in the coach's tools names a type, a
	/// `$ref` or a union of such, as OpenAI's Responses API requires of each,
	/// or the typed coach's every request is refused.
	#[beet::test(timeout_ms = 120000)]
	async fn the_coachs_tools_are_typed() {
		/// The paths under `schema`, at `path`, of each schema naming no
		/// type.
		fn untyped(schema: &Value, path: &str, found: &mut Vec<String>) {
			let unions = ["anyOf", "oneOf"]
				.iter()
				.filter_map(|key| {
					Some((*key, schema.get(key)?.as_list().ok()?))
				})
				.collect::<Vec<_>>();
			if schema.get("type").is_none()
				&& schema.get("$ref").is_none()
				&& unions.is_empty()
			{
				found.push(path.to_string());
			}
			for (key, members) in unions {
				for (index, member) in members.iter().enumerate() {
					untyped(member, &format!("{path}/{key}/{index}"), found);
				}
			}
			for key in ["properties", "$defs"] {
				if let Some(Ok(map)) = schema.get(key).map(Value::as_map) {
					for (name, nested) in map.iter() {
						untyped(nested, &format!("{path}/{key}/{name}"), found);
					}
				}
			}
			for key in ["items", "additionalProperties"] {
				if let Some(nested) =
					schema.get(key).filter(|nested| nested.as_map().is_ok())
				{
					untyped(nested, &format!("{path}/{key}"), found);
				}
			}
		}
		let mut entry = coach().await;
		let surface = entry.sit("per-weekend").unwrap();
		let world = entry.app().world_mut();
		let agent = world
			.query_filtered::<Entity, With<RealtimeStreamer>>()
			.single(world)
			.unwrap();
		let tools = world
			.with_state::<ThreadQuery, _>(|query| query.tools(agent))
			.unwrap();
		tools.len().xpect_greater_than(2);
		let mut found = Vec::new();
		for (_, tool) in tools {
			if let ToolDefinition::Function(func) = tool {
				untyped(
					&func.params_schema().clone().into_inner(),
					func.path(),
					&mut found,
				);
			}
		}
		found.xpect_eq(Vec::<String>::new());
		entry.leave(surface);
	}

	/// Two people on one claim sit in one sitting: the coach joins once and
	/// answers once, and the sitting runs on while either remains.
	#[beet::test(timeout_ms = 120000)]
	async fn two_people_share_a_sitting() {
		let mut entry = coach().await;
		let first = entry.sit("per-weekend").unwrap();
		let second = entry.sit("per-weekend").unwrap();
		entry.outcome("per-weekend").xpect_eq(Ok(Outcome::PASS));
		entry.leave(first);
		entry.outcome("per-weekend").xpect_eq(Ok(Outcome::PASS));
		entry.leave(second);
		let threads = Fixture::threads(&entry.store, "coach/per-weekend").await;
		threads.len().xpect_eq(1);
		coach_joins(&threads[0].1).xpect_eq(1);
		sittings(&entry.store).await[0]
			.iter()
			.filter(|post| post.starts_with("Your assignment"))
			.count()
			.xpect_eq(1);
	}

	/// A sitting on a claim the register lacks cannot open, its seed reading
	/// no row for the claim, and leaves no sitting behind.
	#[beet::test(timeout_ms = 120000)]
	async fn a_sitting_needs_a_registered_claim() {
		let mut entry = coach().await;
		entry
			.sit("no-such-claim")
			.unwrap_err()
			.xpect_contains("acme/claims/no-such-claim is no row");
		Fixture::sittings(&entry.store, "coach/no-such-claim")
			.await
			.len()
			.xpect_eq(0);
	}

	/// The coach's store is the workspace suite's assets: a write under
	/// `docs/` lands there and never in the documents, and a write climbing
	/// out of the scope with `..` is refused, the coach told why.
	#[beet::test(timeout_ms = 120000)]
	async fn the_coach_writes_only_its_notes() {
		let mut entry = coach().await;
		sitting(&mut entry, "per-weekend").unwrap();
		let fixture = Fixture::over(entry.store.clone());
		fixture
			.read("suites/acme/assets/docs/product.md")
			.await
			.xpect_eq("Two traders paid for last weekend.");
		fixture
			.read("docs/product.md")
			.await
			.xpect_contains("TODO(ask decision: monthly or per weekend?)");
		entry
			.store
			.exists(&fwd_path!("suites/acme/assets/docs/brand.md"))
			.await
			.unwrap()
			.xpect_false();
		fixture
			.read("docs/brand.md")
			.await
			.xnot()
			.xpect_contains("escaped");
		sittings(&entry.store).await[0]
			.iter()
			.any(|post| post.contains("climbs out of its container"))
			.xpect_true();
	}

	/// The loop stops at the sitting `next` names, a person's to hold,
	/// saying which claim to sit down with, and runs no coach.
	#[beet::test(timeout_ms = 120000)]
	async fn the_loop_stops_for_a_sitting() {
		let mut entry = FixtureEntry::looping(3).await;
		entry
			.request(Fixture::raise_claim())
			.status()
			.xpect_eq(StatusCode::OK);
		let response = entry.request(Request::get("iterate"));
		response.status().xpect_eq(StatusCode::OK);
		async_ext::block_on(response.text())
			.unwrap()
			.xpect_starts_with("coach per-weekend:");
		sittings(&entry.store).await.len().xpect_eq(0);
		claim(&entry.store, "per-weekend")
			.await
			.status
			.xpect_eq(ClaimStatus::Open);
	}

	/// A decision ask no claim names is the clerk's to raise, so `next` names
	/// a write; once raised, the coach holds the claim.
	#[beet::test]
	async fn a_decision_ask_is_raised_then_coached() {
		let mut fixture = Fixture::new().await;
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with("## Next: write product")
			.xpect_contains("1 decision ask(s) in sections no claim names");
		fixture.answer(Fixture::raise_claim()).await.0.xpect_true();
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with("## Next: coach per-weekend")
			.xpect_contains("per-weekend is fatal at evidence 0 (asserted)");
	}
}
