//! What BlazerodMC is known not to do yet, each with its issue. These differences are still
//! reported, apart from the others. Each rule is as narrow as the traces allow: the direction of the
//! difference and the form of the packets, so that another fault of the same packet stays new.

/// The commands of vanilla that any player has and BlazerodMC does not.
const COMMANDS: [(&str, u32); 8] = [
    ("me", 254),
    ("msg", 254),
    ("tell", 256),
    ("w", 254),
    ("random", 255),
    ("teammsg", 256),
    ("tm", 256),
    ("trigger", 256),
];

/// The gravity of a player standing on the ground, which vanilla sends with a push.
const PUSHED: &str = "y: -0.0783739241897089, z: ";

/// The issue of a difference between the vanilla packets `theirs` and `ours`, all named `name`.
pub(crate) fn packets(name: &str, theirs: &[String], ours: &[String]) -> Option<u32> {
    let none = ours.is_empty();
    let all = |of: &[String], part: &str| of.iter().all(|line| line.contains(part));
    if let Some(command) = name.strip_prefix("commands/") {
        let (_, issue) = COMMANDS.iter().find(|(known, _)| *known == command)?;
        return none.then_some(*issue);
    }
    match name {
        // Entity pushing.
        "set_entity_motion" => (none && all(theirs, PUSHED)).then_some(134),
        // Step sounds. The bot does not decode the packet, so this forgives any sound of this
        // length that vanilla sends and we do not.
        "sound" => {
            (none && all(theirs, "NOT DECODED (UnknownPacket(120)), 32 bytes")).then_some(132)
        }
        // The locator bar.
        "waypoint" => none.then_some(107),
        "update_advancements" => none.then_some(51),
        // We send the recipes of the stonecutter without the sets of accepted items, as many
        // times as vanilla sends both.
        "update_recipes" => (!none
            && theirs.len() == ours.len()
            && all(theirs, "NOT DECODED")
            && all(ours, "item_sets: Nothing, stonecutter_recipes: "))
        .then_some(103),
        // Vanilla sends the entries of the recipes already unlocked, which the bot does not decode:
        // after our empty packet for a new player, in its place for a returning one.
        "recipe_book_add" => {
            let decoded: Vec<&String> = (theirs.iter())
                .filter(|line| !line.contains("NOT DECODED"))
                .collect();
            let returning = decoded.is_empty() && ours.len() == 1;
            let new = !decoded.is_empty() && decoded.into_iter().eq(ours);
            (theirs.iter().filter(|l| l.contains("NOT DECODED")).count() == 1
                && all(ours, "entries: Nothing")
                && (returning || new))
                .then_some(103)
        }
        // Peaceful difficulty restores saturation (`ServerPlayer.tickRegeneration`): a returning
        // player has more than the 5 of a new one (`FoodData`), which is what we send.
        "set_health" => {
            let split = |line: &String| {
                let (head, rest) = line.split_once("saturation: ")?;
                let value = rest.split([' ', '}']).next()?.parse::<f32>().ok()?;
                Some((head.to_owned(), value))
            };
            let restored = |(a, b): (&String, &String)| matches!((split(a), split(b)), (Some(a), Some(b)) if a.0 == b.0 && a.1 > 5.0 && b.1 == 5.0);
            (!none && theirs.len() == ours.len() && theirs.iter().zip(ours).all(restored))
                .then_some(104)
        }
        _ => None,
    }
}

/// The issue of a difference of movement, as [`crate::motion`] words it. It only holds if the push
/// of the same entity is itself missing: [`crate::diff`] checks it.
pub(crate) fn movement(difference: &str) -> Option<u32> {
    // A pushed entity is sent at once (`SteppedInterpolationTracker.getPositionPath`).
    difference
        .ends_with(": start_immediately: {false, true} against {false}")
        .then_some(134)
}

#[cfg(test)]
mod tests {
    use crate::compare;

    const PUSH: &str = "A play set_entity_motion M { entity_id: VarInt(2), movement: LpVec3 { x: 0.1, y: -0.0783739241897089, z: 0.0 } }";
    const STEP: &str = "A play sound NOT DECODED (UnknownPacket(120)), 32 bytes, hash 1";
    const BOOK: &str = "A play recipe_book_add R { entries: Nothing, replace: true }";
    const ENTRIES: &str = "A play recipe_book_add NOT DECODED (TooLong), 171 bytes, hash 2";
    const RECIPES: &str = "A play update_recipes NOT DECODED (TooLong), 900 bytes, hash 3";
    const NO_RECIPES: &str =
        "A play update_recipes U { item_sets: Nothing, stonecutter_recipes: List([]) }";

    fn health(saturation: &str) -> String {
        format!("A play set_health S {{ health: 20.0, saturation: {saturation} }}")
    }

    /// The issues of the differences, and whether one is new.
    fn judge(theirs: &[&str], ours: &[&str]) -> (Vec<String>, bool) {
        let (new, known) = compare(&theirs.join("\n"), &ours.join("\n"));
        let issue = |line: &String| line.split(' ').next().map(str::to_owned);
        (known.iter().filter_map(issue).collect(), !new.is_empty())
    }

    #[test]
    fn each_known_gap_is_listed_apart() {
        let help = "A play commands/help Literal executable: true";
        let me = "A play commands/me Literal executable: false";
        let (full, initial) = (health("16.0"), health("5.0"));
        let cases: [(&[&str], &[&str], &str); 8] = [
            (&[help, me], &[help], "#254"),
            (&[PUSH], &[], "#134"),
            (&[STEP], &[], "#132"),
            (&["A play waypoint W"], &[], "#107"),
            (&["A play update_advancements U"], &[], "#51"),
            (&[RECIPES], &[NO_RECIPES], "#103"),
            // A new player, then a returning one.
            (&[BOOK, ENTRIES], &[BOOK], "#103"),
            (&[full.as_str()], &[initial.as_str()], "#104"),
        ];
        for (theirs, ours, issue) in cases {
            assert_eq!(judge(theirs, ours), (vec![issue.into()], false), "{issue}");
        }
        let returning = judge(&[ENTRIES], &[BOOK]);
        assert_eq!(returning, (vec!["#103".into()], false));
    }

    #[test]
    fn a_neighbouring_fault_stays_new() {
        let help = "A play commands/help Literal executable: true";
        let other = help.replace("true", "false");
        let jump = PUSH.replace("-0.0783739241897089", "0.42");
        let sound = STEP.replace("32 bytes", "40 bytes");
        let extra = BOOK.replace("true", "false");
        let [full, initial, less] = [health("16.0"), health("5.0"), health("0.0")];
        let [full, initial, less] = [full.as_str(), initial.as_str(), less.as_str()];
        let cases: [(&[&str], &[&str]); 17] = [
            (&[help], &[&other]),
            (&[], &[help]),
            (&[&jump], &[]),
            (&[], &[PUSH]),
            (&[&sound], &[]),
            (&[], &[STEP]),
            (&[], &["A play waypoint W"]),
            (&[], &["A play update_advancements U"]),
            // We stop sending the recipes, or send more than vanilla.
            (&[RECIPES], &[]),
            (&[RECIPES], &[NO_RECIPES, NO_RECIPES]),
            (&[BOOK, ENTRIES], &[]),
            (&[ENTRIES], &[]),
            (&[BOOK, ENTRIES], &[BOOK, &extra]),
            (&[ENTRIES], &[BOOK, BOOK]),
            // Another saturation than the initial one on our side, or none.
            (&[full], &[less]),
            (&[full], &[]),
            (&[less], &[initial]),
        ];
        for (theirs, ours) in cases {
            let (known, new) = judge(theirs, ours);
            assert!(new && known.is_empty(), "{theirs:?} / {ours:?}: {known:?}");
        }
    }
}
