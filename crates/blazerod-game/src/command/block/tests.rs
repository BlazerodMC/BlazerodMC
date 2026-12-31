use blazerod_text::Text;

use super::*;

/// `block_state.tsv` holds what vanilla's `BlockStateParser` answers, called by a Java
/// program outside the repository: for `state`, the line, then `ok`, the cursor, the id of
/// the state and the properties given, or `err`, the cursor, the key and the arguments;
/// for `state-suggest`, the line, where the suggestions start and them, a long list being
/// its size, first and last.
#[test]
fn blocks_are_read_and_completed_as_vanilla_does() {
    let mut cases = 0;
    for row in include_str!("../block_state.tsv").lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        let units: Vec<u16> = fields[1].encode_utf16().collect();
        let mut reader = Reader {
            input: &units,
            cursor: 0,
        };
        cases += 1;
        if fields[0] == "state-suggest" {
            let (start, mut values, numbers) = suggestions(&mut reader, false);
            if !numbers {
                values.sort();
            }
            let start = if values.is_empty() { 0 } else { start };
            let shown = match values.len() {
                0..=20 => values.join(" "),
                many => format!("#{many} {} {}", values[0], values[many - 1]),
            };
            assert_eq!(
                (start.to_string().as_str(), shown.as_str()),
                (fields[2], fields[3]),
                "{row}"
            );
            continue;
        }
        match parse_state(&mut reader) {
            Ok(input) => {
                let mut names: Vec<&str> = input.properties.iter().map(|p| p.0).collect();
                names.sort_unstable();
                let found = [
                    "ok".to_owned(),
                    reader.cursor.to_string(),
                    input.state.id().to_string(),
                    names.join(" "),
                ];
                assert_eq!(found[..], fields[2..], "{row}");
            }
            Err(error) => {
                assert_eq!("err", fields[2], "{row}");
                assert_eq!(error.cursor().to_string(), fields[3], "{row}");
                let text = Text::translatable(fields[4].to_owned());
                let text = fields[5..]
                    .iter()
                    .fold(text, |text, arg| text.arg((*arg).to_owned()));
                assert_eq!(error.message(), text, "{row}");
            }
        }
    }
    assert_eq!(cases, 79);
}

#[test]
fn the_data_of_a_block_is_read_and_a_filter_takes_none() {
    let units = |line: &str| line.encode_utf16().collect::<Vec<u16>>();
    let input = units("chest[facing=east]{Items:[]}");
    let mut reader = Reader {
        input: &input,
        cursor: 0,
    };
    assert!(parse_state(&mut reader).unwrap().data.is_some());
    assert_eq!(reader.cursor, input.len());
    for (line, at) in [("chest[facing=east]{Items:[]}", 18), ("#planks{}", 7)] {
        let input = units(line);
        let mut reader = Reader {
            input: &input,
            cursor: 0,
        };
        let error = parse_predicate(&mut reader).unwrap_err();
        assert_eq!(error.cursor(), at, "{line}");
        let text = Text::translatable("The data of a block is not supported yet");
        assert_eq!(error.message(), text);
    }
}

/// `block_predicate.tsv` holds what vanilla's `BlockStateParser` answers to a filter, from
/// the same program: as `block_state.tsv`, a success saying `block`, the id and the
/// properties, or `tag`, how many blocks it has and the properties.
#[test]
fn filters_are_read_and_completed_as_vanilla_does() {
    let mut cases = 0;
    for row in include_str!("../block_predicate.tsv").lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        let units: Vec<u16> = fields[1].encode_utf16().collect();
        let mut reader = Reader {
            input: &units,
            cursor: 0,
        };
        cases += 1;
        if fields[0] == "predicate-suggest" {
            let (start, mut values, numbers) = suggestions(&mut reader, true);
            // As the tree sorts them.
            values.sort();
            if numbers {
                values.sort_by_key(|value| value.parse::<i32>().ok());
            }
            values.dedup();
            let start = if values.is_empty() { 0 } else { start };
            let shown = match values.len() {
                0..=20 => values.join(" "),
                many => format!("#{many} {} {}", values[0], values[many - 1]),
            };
            assert_eq!(
                (start.to_string().as_str(), shown.as_str()),
                (fields[2], fields[3]),
                "{row}"
            );
            continue;
        }
        match parse_predicate(&mut reader) {
            Ok(found) => {
                let (kind, number, mut properties): (_, _, Vec<String>) = match &found {
                    BlockPredicate::Block(input) => (
                        "block",
                        usize::from(input.state.id()),
                        input.properties.iter().map(|p| p.0.to_owned()).collect(),
                    ),
                    BlockPredicate::Tag { ids, properties } => (
                        "tag",
                        ids.len(),
                        properties.iter().map(|(k, v)| format!("{k}={v}")).collect(),
                    ),
                };
                properties.sort_unstable();
                let found = [
                    "ok".to_owned(),
                    reader.cursor.to_string(),
                    kind.to_owned(),
                    number.to_string(),
                    properties.join(" "),
                ];
                assert_eq!(found[..], fields[2..], "{row}");
            }
            Err(error) => {
                assert_eq!("err", fields[2], "{row}");
                assert_eq!(error.cursor().to_string(), fields[3], "{row}");
                let text = Text::translatable(fields[4].to_owned());
                let text = fields[5..]
                    .iter()
                    .fold(text, |text, arg| text.arg((*arg).to_owned()));
                assert_eq!(error.message(), text, "{row}");
            }
        }
    }
    assert_eq!(cases, 49);
}
