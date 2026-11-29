use crate::prelude::*;
use beet::prelude::*;

/// `<HoldClaim/>`: a coach sitting's first step, holding the claim the
/// sitting is about, the `claim` param of the url its window was entered
/// with, ie `coach/per-weekend`, and reading the `test` it opens with from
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
/// Errors outside an entered thread, for an entry with no `claim` param,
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
					entry.parts().get_param("claim").ok_or_else(|| {
						bevyhow!(
							"`<HoldClaim/>` reads the `claim` param of the url \
							 its sitting was entered with, ie `coach/<claim id>`"
						)
					})?;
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
	let held = cx
		.caller
		.with_state::<AncestorQuery<&HeldClaim>, _>(|entity, held| {
			held.get(entity).cloned().map_err(|_| {
				bevyhow!("`<AssignmentWritten/>` runs after a `<HoldClaim/>`")
			})
		})
		.await??;
	match HeldClaim::test_of(&cx.caller, &held.claim).await? == held.opened {
		true => Outcome::PASS,
		false => Outcome::FAIL,
	}
	.xok()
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
	use crate::prelude::*;
	use beet::prelude::*;

	/// The register's claim the sitting holds: the plan's pricing, fatal and
	/// asserted, resting on the section the fixture's decision ask is in.
	const PER_WEEKEND: &str = r#"{
		"id":"per-weekend","claim":"Traders will pay per weekend rather than by the month.",
		"block":"product#pricing","evidence":0,"stakes":"Fatal","status":"Open",
		"test":"","sources":[]}"#;

	/// `eval/put` of [`PER_WEEKEND`], as the clerk raises a claim.
	fn raise_claim() -> Request {
		Fixture::request("eval/put --suite=acme --table=claims")
			.with_param("row", PER_WEEKEND)
	}

	/// What `eval/next` answers of `entry`, as markdown.
	fn next(entry: &mut FixtureEntry) -> String {
		let response = entry.request(
			Request::get("eval/next").with_accept(MediaType::Markdown),
		);
		async_ext::block_on(response.text()).unwrap()
	}

	/// The claim `id` of the register in `store`.
	async fn claim(store: &BlobStore, id: &str) -> Claim {
		RowTable::<Claim>::new(store.with_subdir(fwd_path!("suites/acme")))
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

	/// `coach.bsx` with the held claim raised, as `next` names its sitting,
	/// its sittings torn down as soon as their sitter leaves.
	async fn coach() -> FixtureEntry {
		let mut entry = FixtureEntry::of("coach.bsx").await;
		entry.linger(Duration::ZERO);
		entry
			.request(raise_claim())
			.status()
			.xpect_eq(StatusCode::OK);
		entry
	}

	/// A whole sitting on `claim`: sat down at, run to its outcome, then
	/// left, its thread flushed to the store.
	fn sitting(
		entry: &mut FixtureEntry,
		claim: &str,
	) -> Result<Outcome, String> {
		let surface = entry.sit(claim)?;
		let outcome = entry.outcome(claim);
		entry.leave(surface);
		outcome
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
			.request(raise_claim())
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
			.xpect_contains("1 decision ask(s) no claim names");
		fixture.answer(raise_claim()).await.0.xpect_true();
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with("## Next: coach per-weekend")
			.xpect_contains("per-weekend is fatal at evidence 0 (asserted)");
	}
}
