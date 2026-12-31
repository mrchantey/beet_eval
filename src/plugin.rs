//! The plugin registering every reflect type this crate defines, so an entry,
//! a schema registry or a form resolves them by name.
// named, since the input claim of beet's prelude is another `Claim`
use crate::prelude::Claim;
use crate::prelude::*;
use beet::prelude::*;

/// This crate's types: the rows of every table, the typed documents of every
/// suite and workspace, the check kinds with their params, the verbs, the
/// `<CheckRoutes/>` and `<EvalRoutes/>` mounting them, `<EvalToolset/>`
/// mounting them as an agent's tools, the loop's `<NextUnit/>` and
/// `<RoleSeed/>`, and a coach sitting's `<HoldClaim/>` and its ends, over
/// beet's thread types.
#[derive(Default)]
pub struct EvalPlugin;

impl Plugin for EvalPlugin {
	fn build(&self, app: &mut App) {
		// the text types read validated wherever they are authored, a flag
		// or a route segment included
		LiteralParser::register::<EvalId>(EvalId::literal_parser(
			"an eval id, ie market.competitors-named",
		));
		LiteralParser::register::<Address>(Address::literal_parser(
			"an address, ie product#pricing",
		));
		LiteralParser::register::<RubricRef>(RubricRef::literal_parser(
			"a rubric, ie course/01-business-plan",
		));
		LiteralParser::register::<SourceTag>(SourceTag::literal_parser(
			"a source tag, ie ref:sba",
		));
		app.register_type::<Eval>()
			.register_type::<Rubric>()
			.register_type::<Grade>()
			.register_type::<AnswerApproval>()
			.register_type::<Results>()
			.register_type::<NextStep>()
			.register_type::<SuiteManifest>()
			.register_type::<Workspace>()
			.register_type::<Outline>()
			.register_type::<RenderSpec>()
			.register_type::<Claim>()
			.register_type::<CoachAction>()
			.register_type::<DocumentCheckParams>()
			.register_type::<FrontmatterCheckParams>()
			.register_type::<H1CheckParams>()
			.register_type::<TaglineCheckParams>()
			.register_type::<SummaryCheckParams>()
			.register_type::<SourceTalkCheckParams>()
			.register_type::<AgreesCheckParams>()
			.register_type::<TodosCheckParams>()
			.register_type::<SectionsCheckParams>()
			.register_type::<BlockCheckParams>()
			.register_type::<DocumentCheck>()
			.register_type::<FrontmatterCheck>()
			.register_type::<H1Check>()
			.register_type::<TaglineCheck>()
			.register_type::<SummaryCheck>()
			.register_type::<SourceTalkCheck>()
			.register_type::<AgreesCheck>()
			.register_type::<TodosCheck>()
			.register_type::<SectionsCheck>()
			.register_type::<BlockCheck>()
			.register_type::<EvalCheck>()
			.register_type::<EvalResults>()
			.register_type::<EvalNext>()
			.register_type::<EvalBlocks>()
			.register_type::<EvalWorksheet>()
			.register_type::<EvalProject>()
			.register_type::<EvalNew>()
			.register_type::<EvalGrade>()
			.register_type::<EvalBuild>()
			.register_type::<EvalAnswers>()
			.register_type::<EvalApprove>()
			.register_type::<EvalCells>()
			.register_type::<EvalDeck>()
			.register_type::<EvalRows>()
			.register_type::<TableRow>()
			.register_type::<EvalPut>()
			.register_type::<EvalDrop>()
			.register_type::<NextUnit>()
			.register_type::<RoleSeed>()
			.register_type::<HoldClaim>()
			.register_type::<AssignmentWritten>()
			.register_type::<AssignmentGiven>()
			.add_systems(PostUpdate, hear_replies);
		app.install_types::<(
			ThreadPlugin,
			CheckRoutes,
			EvalRoutes,
			EvalToolset,
		)>();
	}
}

#[cfg(all(test, feature = "cli"))]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	/// This repository's entry names no tag or spread its binary leaves
	/// unregistered.
	#[beet::test]
	fn the_entry_loads() {
		let mut app = App::new();
		app.add_plugins((BeetPlugins, EvalPlugin));
		app.world_mut()
			.spawn(crate_registration!().with_skip_prefix());
		BsxParser::spawn_checked(app.world_mut(), include_str!("../main.bsx"))
			.unwrap();
		app.world_mut().flush();
	}
}
