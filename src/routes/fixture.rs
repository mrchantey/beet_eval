//! The synthetic acme workspace behind a router serving every verb, for the
//! verbs' tests.
use crate::prelude::*;
use beet::prelude::*;
use std::sync::Arc;
use std::sync::Mutex;

/// The fixture at `tests/fixtures/acme` copied into a store of its own, its
/// blank Word form generated through beet's `WordFixture`, beneath a cli
/// server and a router serving the verbs, the check kinds and the store
/// view, as the fixture's `eval.bsx` mounts them, so a request is refused as
/// strictly as a command line is.
pub(crate) struct Fixture {
	world: World,
	router: Entity,
	/// The workspace store, the copy every verb reads and writes.
	pub store: BlobStore,
}

impl Fixture {
	/// The blank form's path in the reader suite.
	pub const FORM: &str =
		"suites/acme_course/assets/forms/01-business-plan.docx";

	/// The business plan's answer sheet in the workspace store.
	pub const ANSWERS: &str = "dist/acme_course/01-business-plan.answers.md";

	/// The register's claim a coach sitting holds: the plan's pricing,
	/// fatal and asserted, resting on the section the fixture's decision
	/// todo is in.
	pub const PER_WEEKEND: &str = r#"{
		"id":"per-weekend","claim":"Traders will pay per weekend rather than by the month.",
		"blocks":["product#pricing"],"evidence":0,"stakes":"Fatal","status":"Open",
		"test":"","sources":[]}"#;

	/// `eval/put` of [`Self::PER_WEEKEND`], as the clerk raises a claim.
	pub fn raise_claim() -> Request {
		Self::request("eval/put --suite=acme --table=claims")
			.with_param("row", Self::PER_WEEKEND)
	}

	/// The fixture, freshly copied.
	pub async fn new() -> Self { Self::over(Self::workspace().await) }

	/// The verbs over `store`, ie a copy a loop has run in.
	pub fn over(store: BlobStore) -> Self {
		let mut world = (AsyncPlugin, RouterPlugin, EvalPlugin).into_world();
		let server = world.spawn((CliServer::default(), store.clone())).id();
		let router = world
			.spawn((
				ChildOf(server),
				Router,
				RequestLogger::default(),
				HelpHandler::default(),
			))
			.id();
		world
			.spawn((ChildOf(router), PathPartial::new("eval")))
			.insert_template(EvalRoutes)
			.unwrap();
		world
			.spawn((ChildOf(router), PathPartial::new("check")))
			.insert_template(CheckRoutes)
			.unwrap();
		world.spawn((ChildOf(router), route::new("view", DocumentView)));
		Self {
			world,
			router,
			store,
		}
	}

	/// A fresh copy of the fixture's workspace, its blank Word form
	/// generated.
	pub async fn workspace() -> BlobStore {
		let source = BlobStore::new(FsStore::new(
			AbsPath::new_manifest_rel("tests/fixtures/acme").unwrap(),
		));
		let store = BlobStore::temp();
		for path in source.list().await.unwrap() {
			store
				.insert(&path, source.get(&path).await.unwrap())
				.await
				.unwrap();
		}
		store
			.insert(
				&fwd_path!(Fixture::FORM),
				Self::blank_form().bytes().to_vec(),
			)
			.await
			.unwrap();
		store
	}

	/// `turns` turns of the fixture's loop, its `iterate` route requested of
	/// a fresh [`FixtureEntry`]: the copy as the roles left it, and the run's
	/// answer.
	pub async fn iterate(turns: u32) -> (BlobStore, Response) {
		let mut entry = FixtureEntry::looping(turns).await;
		let response = entry.request(Request::get("iterate"));
		(entry.store, response)
	}

	/// The request a command line makes, ie
	/// `eval/next --accept=application/json`: its `--accept` is the request's
	/// `Accept`, as the cli server makes it, markdown when unset, as an agent
	/// reads.
	pub fn request(command: &str) -> Request {
		let request = Request::from_cli_str(command);
		let accept = request
			.get_param("accept")
			.map(|accept| MediaType::from_accepts(accept))
			.unwrap_or_else(|| vec![MediaType::Markdown]);
		request.with_header::<header::Accept>(accept)
	}

	/// The answer to a command line: whether it succeeded, and its text.
	pub async fn call(&mut self, command: &str) -> (bool, String) {
		self.answer(Self::request(command)).await
	}

	/// The answer to `request`, for params a command line cannot spell.
	pub async fn answer(&mut self, request: Request) -> (bool, String) {
		let response = self.exchange(request).await;
		let ok = response.status().is_ok();
		(ok, response.text().await.unwrap())
	}

	/// The response to `request`.
	pub async fn exchange(&mut self, request: Request) -> Response {
		self.world.entity_mut(self.router).exchange(request).await
	}

	/// The answer to a command line that must succeed.
	pub async fn ok(&mut self, command: &str) -> String {
		match self.call(command).await {
			(true, text) => text,
			(false, text) => panic!("`{command}` failed: {text}"),
		}
	}

	/// The answer to a command line that must fail.
	pub async fn refused(&mut self, command: &str) -> String {
		match self.call(command).await {
			(false, text) => text,
			(true, text) => panic!("`{command}` succeeded: {text}"),
		}
	}

	/// Every route the router serves.
	pub fn routes(&self) -> Vec<ActionNode> {
		self.tree().flatten_nodes().into_iter().cloned().collect()
	}

	/// The route `request` reaches.
	pub fn route_of(&self, request: &Request) -> Option<ActionNode> {
		self.tree().find(request.path()).cloned()
	}

	fn tree(&self) -> &RouteTree {
		RouteTree::of(&self.world, self.router).unwrap()
	}

	/// The text at `path` in the workspace store.
	pub async fn read(&self, path: &str) -> String {
		String::from_utf8(
			self.store
				.get(&FwdPath::new(path).unwrap())
				.await
				.unwrap()
				.to_vec(),
		)
		.unwrap()
	}

	/// Writes `sheet` as the business plan's answers and approves it.
	pub async fn approved_answers(&mut self, sheet: &str) {
		self.write(Self::ANSWERS, sheet).await;
		self.ok("eval/approve acme_course/01-business-plan --by=ada")
			.await;
	}

	/// Writes `text` at `path` in the workspace store.
	pub async fn write(&self, path: &str, text: &str) {
		self.store
			.insert(&FwdPath::new(path).unwrap(), text.to_string())
			.await
			.unwrap();
	}

	/// Every thread listed under `dir` of the workspace suite's threads in
	/// `store`, ie `clerk/product` for the clerk's threads about the product,
	/// with its posts in order, oldest thread first.
	pub async fn threads(
		store: &BlobStore,
		dir: &str,
	) -> Vec<(Thread, Vec<LoadedPost>)> {
		let records = Self::thread_store(store, dir);
		let mut threads = records.threads().await.unwrap_or_default();
		threads.sort_by_key(|thread| (thread.created(), thread.id()));
		let mut out = Vec::new();
		for thread in threads {
			let posts = records.posts(thread.id()).await.unwrap();
			out.push((thread, posts));
		}
		out
	}

	/// The threads listed under `dir` of the workspace suite's threads in
	/// `store`, kept as its entries' `<DocFolder path="threads"/>` keeps them.
	pub fn thread_store(store: &BlobStore, dir: &str) -> ThreadStore {
		let folder = fwd_path!("threads");
		let store =
			store.with_subfolder(fwd_path!("suites/acme/assets/threads"));
		let kept = TableDocStore::new(
			JsonTableStore::over(store.clone()).unwrap(),
			DocBlobs::beside(&store),
		)
		.with_partition(DocPartition::Child)
		.with_indexes(Thread::indexes().into_iter().chain(Post::indexes()));
		ThreadStore::new(
			&DocStore::new(TableDocStore::temp())
				.with_folder(folder.clone(), DocStore::new(kept)),
			folder.join(&FwdPath::new(dir).unwrap()),
		)
		.unwrap()
	}

	/// The model each post by `author` of every thread listed under `dir`
	/// in `store` was generated by, in order.
	pub async fn models(
		store: &BlobStore,
		dir: &str,
		author: &str,
	) -> Vec<SmolStr> {
		let records = Self::thread_store(store, dir);
		let mut models = Vec::new();
		for (thread, posts) in Self::threads(store, dir).await {
			let opened = records.open(&thread, Reach::Whole).await.unwrap();
			models.extend(
				posts
					.iter()
					.filter(|post| post.author().as_str() == author)
					.filter_map(|post| opened.meta(post.id()))
					.map(|meta| meta.model_slug.clone()),
			);
		}
		models
	}

	/// The texts of every thread listed under `dir` in `store`, each its
	/// posts in order, a function call as `call <tool path>`, its output as
	/// `output <text>`, the log posts left out.
	pub async fn sittings(store: &BlobStore, dir: &str) -> Vec<Vec<String>> {
		Self::threads(store, dir)
			.await
			.into_iter()
			.map(|(_, posts)| {
				posts
					.iter()
					.filter_map(|post| match post.as_agent_post()? {
						AgentPost::FunctionCall(call) => Some(format!(
							"call {}",
							FunctionToolDefinition::decode_name(call.name())
						)),
						AgentPost::FunctionCallOutput(output) => {
							Some(format!("output {}", output.output()))
						}
						_ => Some(post.to_string()),
					})
					.collect()
			})
			.collect()
	}

	/// The blank business plan form: a name cell, a description box sharing
	/// its cell with its prompt and a red instruction sentence, and a Surveys
	/// checkbox.
	pub fn blank_form() -> MediaBytes {
		WordFixture::new(
			"<w:tbl><w:tr>\
			 <w:tc><w:p><w:r><w:t>Business Name</w:t></w:r></w:p></w:tc>\
			 <w:tc><w:p/></w:tc>\
			 </w:tr></w:tbl>\
			 <w:tbl><w:tr><w:tc>\
			 <w:p><w:r><w:t>Briefly describe your business:</w:t></w:r></w:p>\
			 <w:p><w:r><w:rPr><w:color w:val=\"FF0000\"/></w:rPr><w:t>(Please delete this sentence once completed)</w:t></w:r></w:p>\
			 </w:tc></w:tr></w:tbl>\
			 <w:p><w:sdt><w:sdtPr><w14:checkbox><w14:checked w14:val=\"0\"/></w14:checkbox></w:sdtPr>\
			 <w:sdtContent><w:r><w:t>\u{2610}</w:t></w:r></w:sdtContent></w:sdt>\
			 <w:r><w:t xml:space=\"preserve\"> Surveys</w:t></w:r></w:p>",
		)
		.bytes()
	}

	/// `func` run on `source` read into a world of the formats.
	pub fn read_with<O>(
		source: &MediaBytes,
		func: impl FnOnce(&mut World, Entity) -> O,
	) -> O {
		let mut world =
			(TemplatePlugin, RecordPlugin, OoxmlPlugin).into_world();
		let root = world.spawn_empty().id();
		ParseContext::new(&mut world.entity_mut(root), source)
			.parse()
			.unwrap();
		func(&mut world, root)
	}

	/// The cells of `form`, as a build lists them.
	pub fn cells_of(form: &MediaBytes) -> Vec<FormCell> {
		Self::read_with(form, FormCell::listing)
	}

	/// `source` read and written as `media_type`, ie an HTML scene of cards
	/// as a deck.
	pub fn written(source: &MediaBytes, media_type: MediaType) -> MediaBytes {
		Self::read_with(source, |world, root| {
			DocRenderers::render(
				world,
				root,
				&RequestParts::get("/").with_accept(media_type),
			)
			.unwrap()
		})
	}
}

/// One of the fixture's entries built as the binary builds it, over a fresh
/// copy of the workspace, every agent scripted: `iterate.bsx`, the loop at
/// `iterate` and each role at its own route, ie `grade/product`, or
/// `coach.bsx`, the coach's sittings held by its `coach/:claim` route, sat in
/// by [`Self::sit`].
pub(crate) struct FixtureEntry {
	app: App,
	router: Entity,
	/// The workspace store, the copy every role reads and writes.
	pub store: BlobStore,
}

impl FixtureEntry {
	/// `iterate.bsx` over a fresh copy of the workspace, built and disarmed.
	pub async fn new() -> Self { Self::of("iterate.bsx").await }

	/// `iterate.bsx` whose loop takes `turns` turns a run, in place of its
	/// own count, over a fresh copy of the workspace.
	pub async fn looping(turns: u32) -> Self {
		let store = Fixture::workspace().await;
		let path = fwd_path!(FixtureEntry::LOOP_THREAD);
		let source =
			String::from_utf8(store.get(&path).await.unwrap().to_vec())
				.unwrap();
		let count = "total_times=3";
		source.contains(count).xpect_true();
		store
			.insert(
				&path,
				source.replace(count, &format!("total_times={turns}")),
			)
			.await
			.unwrap();
		Self::build(store, "iterate.bsx").await
	}

	/// `iterate.bsx` over `store`, ie a copy a loop has run in.
	pub async fn over(store: BlobStore) -> Self {
		Self::build(store, "iterate.bsx").await
	}

	/// The entry `name` over a fresh copy of the workspace, built and
	/// disarmed.
	pub async fn of(name: &str) -> Self {
		Self::build(Fixture::workspace().await, name).await
	}

	/// The template of the loop's thread, its turns a run its one count.
	const LOOP_THREAD: &str = "templates/LoopThread.bsx";

	/// `coach.bsx` over `store` with the held claim raised, as `next` names
	/// its sitting, its sittings torn down as soon as their sitter leaves.
	pub async fn coach_over(store: BlobStore) -> Self {
		let mut entry = Self::build(store, "coach.bsx").await;
		entry.linger(Duration::ZERO);
		entry
			.request(Fixture::raise_claim())
			.status()
			.xpect_eq(StatusCode::OK);
		entry
	}

	/// The entry `name` over `store`, built as the binary builds it and
	/// disarmed.
	async fn build(store: BlobStore, name: &str) -> Self {
		let mut app = App::new();
		// the navigator and its page host, so a sitting opens a surface, and
		// the thread's view, composer and voice bar the page holds
		app.add_plugins(MinimalPlugins).install_types::<(
			RouterPlugin,
			NavigatorPlugin,
			PageHostPlugin,
			EvalPlugin,
			ThreadUiPlugin,
		)>();
		// loaded as a launch loads it, held inert so its declared servers stay
		// down, and a request host so what each request does stays live
		let resolved =
			ResolvedEntry::source(store.clone(), FwdPath::new(name).unwrap());
		let root = app
			.world_mut()
			.run_async_local_then(async move |world| {
				entry_build::load_entry(
					&world,
					&resolved,
					BlobCache::new(BlobStore::temp()),
					(Inert, RequestHost, PackageStore),
				)
				.await
			})
			.await
			.unwrap();
		// the documents its instances load land before a request is served
		TemplatePending::settle_owned(app.world_mut()).await;
		let router = app
			.world_mut()
			.run_system_cached_with::<_, Result<Entity>, _, _>(
				find_router,
				root,
			)
			.unwrap()
			.unwrap();
		Self { app, router, store }
	}

	/// The response to `request`, the app updated until it answers.
	pub fn request(&mut self, request: Request) -> Response {
		self.until(self.router, async move |router| {
			router.exchange(request).await
		})
	}

	/// A person sitting down at `coach/<at>`, `at` the claim and what
	/// follows it, ie `per-weekend/call?voice=true`: a surface opened on the
	/// url as a terminal opens one ([`PageHost::open`]), answered once its
	/// page is bound, its window then attending the claim's held thread.
	/// Despawning it, [`Self::leave`], is the sitter leaving.
	///
	/// ## Errors
	///
	/// Errors with the page's [`NavigationError`] when the sitting cannot
	/// open, ie its seed cannot be read, the surface closed again.
	pub fn sit(&mut self, at: &str) -> Result<Entity, String> {
		let url = format!("/coach/{at}");
		let (surface, page) = self
			.until(self.router, async move |router| {
				let surface = router
					.world()
					.spawn(PageHost::open(
						router.id(),
						url,
						DoubleBuffer::new(UVec2::new(80, 24)),
					))
					.await;
				let page = PageHost::bound_page(&surface).await?;
				Ok::<_, BevyError>((surface.id(), page))
			})
			.unwrap();
		let world = self.app.world_mut();
		match world.get::<NavigationError>(page).cloned() {
			Some(NavigationError(message)) => {
				world.entity_mut(surface).despawn();
				Err(message)
			}
			None => Ok(surface),
		}
	}

	/// What the sitting on `claim` ran to, the app updated until its held
	/// thread's behavior finishes ([`HeldThread::outcome`]), its error as
	/// text.
	pub fn outcome(&mut self, claim: &str) -> Result<Outcome, String> {
		let claim = SmolStr::from(claim);
		self.update_until(move |world| {
			world
				.query::<&HeldThread>()
				.iter(world)
				.find(|held| {
					world.get::<ThreadEntry>(held.window()).is_some_and(
						|entry| {
							entry.parts().captures().joined("claim").as_deref()
								== Some(claim.as_str())
						},
					)
				})
				.and_then(|held| held.outcome().clone())
		})
	}

	/// The sitter at `surface` leaving, the app updated until every held
	/// thread left unattended is torn down, its records flushed to the store,
	/// a linger after, so a sitting another sitter still attends runs on.
	pub fn leave(&mut self, surface: Entity) {
		self.app.world_mut().entity_mut(surface).despawn();
		self.update_until(|world| {
			world
				.query_filtered::<(), (With<HeldThread>, Without<Attendees>)>()
				.iter(world)
				.next()
				.is_none()
				.then_some(())
		});
	}

	/// Every held thread's behavior run on for `linger` after its last
	/// sitter leaves, in place of the route's own.
	pub fn linger(&mut self, linger: Duration) {
		let world = self.app.world_mut();
		for mut hold in world.query::<&mut HoldThread>().iter_mut(world) {
			hold.until = HoldUntil::Unattended(linger);
		}
	}

	/// The app the entry runs in, to pump in real time, ie on the audio rig.
	pub fn app(&mut self) -> &mut App { &mut self.app }

	/// The sitter pressing the voice toggle of the bar on their page, as a
	/// terminal's `Enter` on it does.
	#[cfg(feature = "rig")]
	pub fn press_voice(&mut self) {
		let world = self.app.world_mut();
		let bar = world
			.query_filtered::<Entity, With<VoiceControls>>()
			.single(world)
			.unwrap();
		let toggle = world
			.with_state::<(Query<&Children>, Query<&Element>), _>(
				|(children, elements)| {
					children.iter_descendants(bar).find(|entity| {
						elements
							.get(*entity)
							.is_ok_and(|element| element.tag() == "button")
					})
				},
			)
			.unwrap();
		world.entity_mut(toggle).trigger(PointerUp::new(toggle));
	}

	/// The sitter typing `text` into the composer on their page and
	/// submitting it.
	#[cfg(feature = "rig")]
	pub fn type_post(&mut self, text: &str) {
		let world = self.app.world_mut();
		let form = world
			.query_filtered::<Entity, With<CreatePostForm>>()
			.single(world)
			.unwrap();
		world.trigger(Submit {
			form,
			values: Value::Map(
				[("message".into(), Value::new(text))].into_iter().collect(),
			),
		});
	}

	/// What `func` answers of `entity`, the app updated until it does.
	fn until<O: 'static + Send>(
		&mut self,
		entity: Entity,
		func: impl 'static + AsyncFnOnce(AsyncEntity) -> O,
	) -> O {
		let answer = Arc::new(Mutex::new(None));
		let out = answer.clone();
		self.app.world_mut().entity_mut(entity).run_async_local(
			|entity| async move {
				*out.lock().unwrap() = Some(func(entity).await);
				Ok(())
			},
		);
		self.update_until(move |_| answer.lock().unwrap().take())
	}

	/// The app updated until `func` answers of its world.
	fn update_until<O>(
		&mut self,
		mut func: impl FnMut(&mut World) -> Option<O>,
	) -> O {
		for _ in 0..20_000 {
			self.app.update();
			if let Some(answer) = func(self.app.world_mut()) {
				return answer;
			}
		}
		panic!("the entry did not answer");
	}
}
