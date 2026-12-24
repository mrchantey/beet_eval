use super::*;
// named, since the input claim of beet's prelude is another `Claim`
use crate::prelude::Claim;
use crate::prelude::*;
use beet::prelude::*;

/// `eval/put`: writes one row of a suite's table, refused unless it parses
/// as the table's type and keeps the law `eval/check` holds every row to: an
/// eval's prose, levels, anchors and check params, an id no other suite
/// defines, a rubric's citations of known evals at levels they reach, a coach
/// action's served sections and a claim's slug and blocks. How a person or an
/// agent adds or changes an eval, a rubric, a render spec, a coach action or
/// a claim. The row is given inline with `--row`, its JSON text, which an
/// agent's `<RouteTool>` call sends from the object it passes, or drafted into
/// the workspace store and named with `--from`.
#[action(route = "put")]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn EvalPut(
	/// The suite whose table takes the row.
	#[param]
	suite: SmolStr,
	/// The table the row is written to.
	#[param]
	table: SuiteTable,
	/// The row in its stored form, replacing any of the same key.
	#[param]
	row: Option<Value>,
	/// The workspace store path of a file holding the row, in place of
	/// `--row`, for a row too long for a command line.
	#[param]
	from: Option<FwdPath>,
	cx: ActionContext<Request>,
) -> Result<Response> {
	let workspace = LoadedWorkspace::of(&cx.caller).await?;
	let loaded = workspace
		.suite(&suite)
		.ok_or_else(|| bevyhow!("the workspace names no suite {}", suite))?;
	let store = &loaded.store;
	let row = match (row, from) {
		// a command line's text that is no JSON object, refused as the JSON
		// it fails to be
		(Some(Value::Str(text)), None) => {
			MediaType::Json.deserialize::<Value>(text.as_bytes())?
		}
		(Some(row), None) => row,
		(None, Some(from)) => MediaType::Json
			.deserialize::<Value>(&workspace.store.get(&from).await?)?,
		_ => bevybail!("give the row with exactly one of `--row` and `--from`"),
	};
	let outline = workspace.outline().ok();
	let problems = 'put: {
		match table {
			SuiteTable::Evals => {
				let eval = match Put::parse::<Eval>(row, table) {
					Ok(eval) => eval,
					Err(refused) => break 'put refused,
				};
				let mut problems =
					Laws::eval_row(&cx.caller, &eval, outline).await;
				if let Some(other) = workspace
					.eval(&eval.id)
					.filter(|existing| existing.suite != loaded.manifest.name)
				{
					problems.push(format!(
						"{} is already defined in {}",
						eval.id, other.suite
					));
				}
				Put::finish(
					problems,
					RowTable::<Eval>::new(store.clone()).push(eval),
				)
				.await?
			}
			SuiteTable::Rubrics => {
				let rubric = match Put::parse::<Rubric>(row, table) {
					Ok(rubric) => rubric,
					Err(refused) => break 'put refused,
				};
				let problems = Laws::rubric(&workspace, &rubric);
				Put::finish(
					problems,
					RowTable::<Rubric>::new(store.clone()).push(rubric),
				)
				.await?
			}
			SuiteTable::Render => {
				let spec = match Put::parse::<RenderSpec>(row, table) {
					Ok(spec) => spec,
					Err(refused) => break 'put refused,
				};
				let problems = Laws::prose(&spec);
				Put::finish(
					problems,
					RowTable::<RenderSpec>::new(store.clone()).push(spec),
				)
				.await?
			}
			SuiteTable::Actions => {
				let action = match Put::parse::<CoachAction>(row, table) {
					Ok(action) => action,
					Err(refused) => break 'put refused,
				};
				let problems = Laws::action(&action, outline);
				Put::finish(
					problems,
					RowTable::<CoachAction>::new(store.clone()).push(action),
				)
				.await?
			}
			SuiteTable::Claims => {
				let claim = match Put::parse::<Claim>(row, table) {
					Ok(claim) => claim,
					Err(refused) => break 'put refused,
				};
				let claims = RowTable::<Claim>::new(store.clone());
				let mut problems = Laws::claim(&claim, outline);
				if !claims.exists(&claim.id).await? {
					let held = claims.all().await?.0.len();
					if held >= Claim::REGISTER_LIMIT {
						problems.push(format!(
							"the register holds {held} claims, its limit: add the section to the `blocks` of the claim it rests on, or merge two claims one conversation would test"
						));
					}
				}
				Put::finish(problems, claims.push(claim)).await?
			}
		}
	};
	match problems.is_empty() {
		true => Response::ok_text(format!("put {}/{}\n", suite, table)),
		false => refusal(format!("{}\n", problems.join("\n"))),
	}
	.xok()
}

/// A put written only when its row keeps the law.
struct Put;

impl Put {
	/// `row` as `T`, or the one problem a row of another shape is, naming
	/// what failed so a caller fixes the row rather than guessing.
	fn parse<T: serde::de::DeserializeOwned>(
		row: Value,
		table: SuiteTable,
	) -> Result<T, Vec<String>> {
		row.into_serde::<T>()
			.map_err(|err| vec![format!("the row is no {table} row: {err}")])
	}

	async fn finish(
		problems: Vec<String>,
		write: impl Future<Output = Result>,
	) -> Result<Vec<String>> {
		if problems.is_empty() {
			write.await?;
		}
		problems.xok()
	}
}

#[cfg(test)]
mod test {
	use crate::prelude::Claim;
	use crate::prelude::*;
	use beet::prelude::*;

	#[beet::test]
	async fn puts_rows_that_keep_the_law() {
		let mut fixture = Fixture::new().await;
		let put = |statement: &str| {
			Request::from_cli_str("eval/put")
				.with_param("suite", "acme_biz")
				.with_param("table", "evals")
				.with_param(
					"row",
					&format!(
						"{{\"id\":\"brand.name-cleared\",\"statement\":\"{statement}\",\
						 \"levels\":\"Generic\",\"sources\":[\"inferred\"],\
						 \"anchor\":\"brand#name-and-tagline\",\"note\":null}}"
					)
					.as_str(),
				)
		};
		let (ok, text) = fixture.answer(put("Cleared. Twice.")).await;
		ok.xpect_false();
		text.xpect_contains("exactly one sentence");
		fixture
			.answer(put("The name is cleared against the register."))
			.await
			.xpect_eq((true, "put acme_biz/evals\n".to_string()));
		fixture
			.ok("eval/check")
			.await
			.xpect_starts_with("21 evals (6 judged, 15 checked)");
	}

	/// A row drafted into the workspace store is put by its path.
	#[beet::test]
	async fn puts_a_row_from_the_store() {
		let mut fixture = Fixture::new().await;
		let mut eval =
			fixture.read("suites/acme_biz/evals/product.origin").await;
		eval = eval.replace("\"Generic\"", "{\"Binary\": {\"check\": null}}");
		fixture
			.store
			.insert(&fwd_path!("drafts/origin.json"), eval)
			.await
			.unwrap();
		fixture
			.ok(
				"eval/put --suite=acme_biz --table=evals --from=drafts/origin.json",
			)
			.await
			.xpect_eq("put acme_biz/evals\n");
		fixture
			.read("suites/acme_biz/evals/product.origin")
			.await
			.xpect_contains("\"Binary\"");
		fixture
			.refused("eval/put --suite=acme_biz --table=evals")
			.await
			.xpect_contains("exactly one of `--row` and `--from`");
	}

	/// A claim put as an agent's tool call puts it, its row JSON text, is
	/// held to the claim law: a slug id, one sentence, and blocks the outline
	/// declares; a claim the law refuses is never written, and `eval/drop`
	/// retires one.
	#[beet::test]
	async fn puts_claims_that_keep_the_law() {
		let mut fixture = Fixture::new().await;
		let put = |id: &str, block: &str, evidence: u8| {
			Fixture::request("eval/put --suite=acme --table=claims").with_param(
				"row",
				&format!(
					r#"{{"id":"{id}","claim":"Traders pay per weekend.",
						"blocks":["{block}"],"evidence":{evidence},"stakes":"Fatal",
						"status":"Open","test":"","sources":[]}}"#
				),
			)
		};
		fixture
			.answer(put("per-weekend", "product#pricing", 1))
			.await
			.xpect_eq((true, "put acme/claims\n".to_string()));
		let (ok, text) = fixture
			.answer(put("Per Weekend", "product#nowhere", 1))
			.await;
		ok.xpect_false();
		text.xpect_contains("must be a slug").xpect_contains(
			"block product#nowhere: names a section the outline does not declare",
		);
		let (ok, text) =
			fixture.answer(put("too-sure", "product#pricing", 4)).await;
		ok.xpect_false();
		text.xpect_contains("evidence 4 is not 0 to 3");
		// a row of another shape is refused naming what it lacks
		let response = fixture
			.exchange(
				Fixture::request("eval/put --suite=acme --table=claims")
					.with_param("row", r#"{"slug":"per-weekend"}"#),
			)
			.await;
		response
			.status()
			.xpect_eq(StatusCode::UNPROCESSABLE_CONTENT);
		response
			.text()
			.await
			.unwrap()
			.xpect_contains("the row is no claims row")
			.xpect_contains("missing field `id`");
		fixture
			.ok("eval/rows --suite=acme --table=claims")
			.await
			.xpect_contains("1 row")
			.xpect_contains("### per-weekend");
		// a full register refuses a new claim and still takes a held one back
		for index in 1..Claim::REGISTER_LIMIT {
			fixture
				.answer(put(&format!("claim-{index}"), "product#pricing", 0))
				.await
				.0
				.xpect_true();
		}
		let (ok, text) =
			fixture.answer(put("one-more", "product#pricing", 0)).await;
		ok.xpect_false();
		text.xpect_contains("the register holds 12 claims, its limit");
		fixture
			.answer(put("per-weekend", "product#pricing", 2))
			.await
			.0
			.xpect_true();
		fixture
			.ok("eval/drop --suite=acme --table=claims --key=per-weekend")
			.await
			.xpect_eq("dropped acme/claims/per-weekend\n");
	}
}
