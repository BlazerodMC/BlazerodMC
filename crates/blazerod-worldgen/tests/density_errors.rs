//! A malformed datapack is refused at load time, with a message saying what is wrong.

use blazerod_worldgen::density::Registries;
use serde_json::{Map, Value, json};

const SETTINGS: &str = "test:settings";
const NOISE: &str = r#"{"base_amplitude":1.0,"base_octave":-3,"octave_count":1}"#;
/// The most octaves a noise may have: 64 Perlin noises a sample.
const WIDE_NOISE: &str = r#"{"base_amplitude":1.0,"base_octave":-3,"octave_count":32}"#;

fn settings(router: Value) -> Value {
    json!({
        "legacy_random_source": false,
        "sea_level": 63,
        "noise": {"min_y": -64, "height": 384},
        "noise_router": router,
    })
}

fn registries(functions: &[(String, Value)], router: Value) -> Registries {
    let text = |value: &Value| Value::String(value.to_string());
    let functions: Map<String, Value> = functions
        .iter()
        .map(|(name, json)| (name.clone(), text(json)))
        .collect();
    let entries = json!({
        "worldgen/density_function": functions,
        "worldgen/noise": {"test:noise": NOISE, "test:wide": WIDE_NOISE},
        "worldgen/noise_settings": {SETTINGS: text(&settings(router))},
    });
    Registries::from_entries(&entries).unwrap()
}

/// The error message of loading `function`, next to the named functions.
fn refused(function: Value, named: &[(String, Value)]) -> String {
    match registries(named, json!({})).function(&function, SETTINGS, 0) {
        Ok(_) => panic!("accepted: {function}"),
        Err(error) => error.to_string(),
    }
}

fn named(name: &str, json: Value) -> (String, Value) {
    (format!("test:{name}"), json)
}

fn chain(links: usize) -> Vec<(String, Value)> {
    let mut functions: Vec<_> = (0..links)
        .map(|i| {
            let next = json!({"type": "abs", "input": format!("test:f{}", i + 1)});
            named(&format!("f{i}"), next)
        })
        .collect();
    functions.push(named(&format!("f{links}"), json!(-2.0)));
    functions
}

#[test]
fn cycles_missing_references_and_depth_are_errors() {
    let cycle = [
        named("a", json!({"type": "abs", "input": "test:b"})),
        named("b", json!({"type": "add", "left": 1, "right": "test:a"})),
    ];
    assert!(refused(json!("test:a"), &cycle).contains("reference cycle through test:a"));
    let own = [named("a", json!("test:a"))];
    assert!(refused(json!("test:a"), &own).contains("cycle"));
    assert!(refused(json!("test:none"), &[]).contains("unknown density function: test:none"));
    assert!(refused(json!("test:a"), &chain(0)).contains("unknown density function: test:a"));
    assert!(refused(json!("test:f0"), &chain(10_000)).contains("nested"));

    // The limit also applies to the graph: three chains short to read, each ending on the
    // previous one already built, make a graph that is too deep.
    let mut functions = chain(90);
    for (chain, onto) in [("g", "test:f0"), ("h", "test:g0")] {
        for i in 0..90 {
            let next = if i == 89 {
                json!(onto)
            } else {
                json!(format!("test:{chain}{}", i + 1))
            };
            let link = json!({"type": "abs", "input": next});
            functions.push(named(&format!("{chain}{i}"), link));
        }
    }
    let all = json!({"type": "add", "left": "test:f0",
        "right": {"type": "add", "left": "test:g0", "right": "test:h0"}});
    assert!(refused(all, &functions).contains("nested"));

    // Just under the limit, the function loads and evaluates without overflowing the stack.
    // 400 KiB at `opt-level = 1`, which needs 129, is the margin which the 2 MiB of a test
    // thread leave to a debug build, which needs 641.
    on_a_stack_of(400, || {
        let registries = registries(&chain(99), json!({}));
        let function = registries.function(&json!("test:f0"), SETTINGS, 0).unwrap();
        assert_eq!(function.sample(0, 0, 0), 2.0);
    });
}

/// Runs `test` on a thread of `kib` KiB of stack: an overflow ends the test program.
fn on_a_stack_of(kib: usize, test: fn()) {
    let thread = std::thread::Builder::new().stack_size(kib << 10);
    thread.spawn(test).unwrap().join().unwrap();
}

#[test]
fn unbounded_work_is_an_error() {
    // Each link uses the next one twice: 2^30 evaluations in thirty lines.
    let mut functions: Vec<_> = (0..30)
        .map(|i| {
            let next = format!("test:f{}", i + 1);
            let link = json!({"type": "add", "left": next, "right": next});
            named(&format!("f{i}"), link)
        })
        .collect();
    functions.push(named("f30", json!({"type": "abs", "input": 1})));
    let message = "evaluations for one block";
    assert!(refused(json!("test:f0"), &functions).contains(message));

    // A surface search over a million cells of a function that is not free.
    let density = json!({"type": "abs", "input": {"type": "abs", "input": 1}});
    let search = |upper_bound: Value| {
        json!({"type": "find_top_surface", "density": density, "upper_bound": upper_bound,
               "lower_bound": -64, "cell_height": 1})
    };
    assert!(refused(search(json!(1_000_000)), &[]).contains(message));
    let endless = json!({"type": "beardifier"});
    assert!(refused(search(endless), &[]).contains(message));

    // Less than one cell between the bounds still costs one probe: here some 1,500,000
    // evaluations, searched twice.
    let costly: Vec<_> = (0..19)
        .map(|i| {
            let next = format!("test:g{}", i + 1);
            let link = json!({"type": "add", "left": next, "right": next});
            named(&format!("g{i}"), link)
        })
        .chain([named("g19", json!({"type": "abs", "input": 1}))])
        .collect();
    let search_once = json!({"type": "find_top_surface", "density": "test:g0",
                             "upper_bound": 32, "lower_bound": -1, "cell_height": 64});
    let twice = json!({"type": "add", "left": search_once, "right": search_once});
    assert!(refused(twice, &costly).contains(message));

    // Three thousand million below zero: the top cell wraps to a huge start.
    let below = json!({"type": "find_top_surface", "density": density, "lower_bound": -4064,
                       "upper_bound": {"type": "mul", "left": -3000, "right": 1000000},
                       "cell_height": 7});
    assert!(refused(below, &[]).contains(message));

    // The span of this gradient does not fit in an `i32`: its values would leave its bounds,
    // on which the count of the probes relies.
    for (from, to) in [(i32::MIN, i32::MAX), (i32::MAX, i32::MIN), (-2, i32::MAX)] {
        let wide = json!({"type": "gradient", "axis": "x", "from_coordinate": from,
                          "to_coordinate": to, "from_value": 0, "to_value": 1});
        let error = refused(search(wide), &[]);
        assert!(error.contains("to_coordinate"), "{error}");
    }

    // A `NaN` upper bound starts the search at 0, above its negative maximum.
    let zero = json!({"type": "gradient", "axis": "x", "from_coordinate": 0, "to_coordinate": 1,
                      "from_value": 0, "to_value": 0});
    let nan = json!({"type": "mul", "right": zero,
                     "left": {"type": "reciprocal", "input": {
                         "type": "gradient", "axis": "x", "from_coordinate": -2,
                         "to_coordinate": 2, "from_value": -1, "to_value": 1}}});
    let search_nan = json!({"type": "find_top_surface", "density": "test:g6",
                            "upper_bound": {"type": "add", "left": nan, "right": -5000},
                            "lower_bound": -4064, "cell_height": 1});
    assert!(refused(search_nan, &costly).contains(message));
    let registries = registries(&[], json!({}));
    assert!(
        registries
            .function(&search(json!(320)), SETTINGS, 0)
            .is_ok()
    );
}

/// A spline whose values hold `levels - 1` more splines, the innermost one reading
/// `coordinate`.
fn nested_spline(levels: usize, coordinate: &str) -> Value {
    let mut spline = json!({"coordinate": coordinate, "points": [
        {"location": 0, "derivative": 0, "value": 1}]});
    for _ in 1..levels {
        spline = json!({"coordinate": 0, "points": [
            {"location": 0, "derivative": 0, "value": spline}]});
    }
    json!({"type": "spline", "spline": spline})
}

fn spline_chain(links: usize, levels: usize) -> Vec<(String, Value)> {
    let mut functions: Vec<_> = (0..links)
        .map(|i| {
            let next = format!("test:f{}", i + 1);
            named(&format!("f{i}"), nested_spline(levels, &next))
        })
        .collect();
    functions.push(named(&format!("f{links}"), json!(0.5)));
    functions
}

#[test]
fn spline_levels_count_as_nested_functions() {
    // 2 MiB, twice the usual size of a thread which loads, must do in a debug build, which needs
    // 577 KiB. At `opt-level = 1`, which needs 193, the same margin is 672 KiB.
    on_a_stack_of(672, || {
        let message = refused(json!("test:f0"), &spline_chain(99, 33));
        assert!(message.contains("nested"), "{message}");
        // Under the limits of depth and of work, it loads and evaluates.
        let registries = registries(&spline_chain(2, 8), json!({}));
        let function = registries.function(&json!("test:f0"), SETTINGS, 0).unwrap();
        assert_eq!(function.sample(0, 0, 0), 1.0);
    });
}

#[test]
fn both_values_of_a_spline_count_as_work() {
    // Each level may compute two values, each reading the next function: 2^21 in all.
    let functions: Vec<_> = (0..21)
        .map(|i| {
            let next = format!("test:f{}", i + 1);
            let inner = json!({"coordinate": next, "points": [
                {"location": 0, "derivative": 0, "value": 1}]});
            let outer = json!({"coordinate": 0, "points": [
                {"location": 0, "derivative": 0, "value": inner}]});
            named(&format!("f{i}"), json!({"type": "spline", "spline": outer}))
        })
        .chain([named("f21", json!(0.5))])
        .collect();
    let message = refused(json!("test:f0"), &functions);
    assert!(message.contains("evaluations for one block"), "{message}");
}

#[test]
fn the_points_of_a_spline_count_as_work() {
    // 2000 points to walk, 2^11 times: 4,000,000 steps for a dozen short functions.
    let points: Vec<_> = (0..2000)
        .map(|i| json!({"location": i, "derivative": 0, "value": 1}))
        .collect();
    let spline = json!({"type": "spline", "spline": {"coordinate": 0.5, "points": points}});
    let functions: Vec<_> = (0..11)
        .map(|i| {
            let next = format!("test:f{}", i + 1);
            let link = json!({"type": "add", "left": next, "right": next});
            named(&format!("f{i}"), link)
        })
        .chain([named("f11", spline)])
        .collect();
    let message = refused(json!("test:f0"), &functions);
    assert!(message.contains("evaluations for one block"), "{message}");
    // One walk of the same points is nothing.
    let registries = registries(&functions, json!({}));
    let spline = json!("test:f11");
    assert!(registries.function(&spline, SETTINGS, 0).is_ok());
}

#[test]
fn the_octaves_of_a_noise_count_as_work() {
    // `leaf`, 2^`links` times.
    let doubled = |links: usize, leaf: Value| -> Vec<(String, Value)> {
        (0..links)
            .map(|i| {
                let next = format!("test:f{}", i + 1);
                let link = json!({"type": "add", "left": next, "right": next});
                named(&format!("f{i}"), link)
            })
            .chain([named(&format!("f{links}"), leaf)])
            .collect()
    };
    let noise = |name| json!({"type": "noise", "noise": name, "xz_scale": 1, "y_scale": 1});
    let message = "evaluations for one block";
    // 2^15 samples of 64 octaves, or of 2.
    let wide = doubled(15, noise("test:wide"));
    assert!(refused(json!("test:f0"), &wide).contains(message));
    let narrow = registries(&doubled(15, noise("test:noise")), json!({}));
    assert!(narrow.function(&json!("test:f0"), SETTINGS, 0).is_ok());
    // 2^12 times the 625 cells around the end islands.
    let islands = doubled(12, json!({"type": "end_outer_islands"}));
    assert!(refused(json!("test:f0"), &islands).contains(message));
}

#[test]
fn what_a_volume_holds_on_to_is_bounded() {
    fn sum(leaves: &[Value]) -> Value {
        match leaves {
            [leaf] => leaf.clone(),
            _ => {
                let (left, right) = leaves.split_at(leaves.len() / 2);
                json!({"type": "add", "left": sum(left), "right": sum(right)})
            }
        }
    }
    let cache = json!({"type": "cache", "input": {"type": "abs", "input": 1}});
    let select = |count: usize| {
        json!({"type": "interval_select", "input": 0, "thresholds": vec![0; count - 1],
               "functions": vec![1; count]})
    };
    let message = "values kept over a volume";
    for tree in [sum(&vec![cache.clone(); 513]), select(513)] {
        let refusal = refused(tree, &[]);
        assert!(refusal.contains(message), "{refusal}");
    }
    let registries = registries(&[], json!({}));
    for tree in [sum(&vec![cache; 512]), select(500)] {
        assert!(registries.function(&tree, SETTINGS, 0).is_ok());
    }
}

#[test]
fn heights_outside_those_of_a_dimension_are_errors() {
    let gradient = |offset: i32| {
        json!({"type": "gradient", "axis": "y", "from_coordinate": {"above_bottom": offset},
               "to_coordinate": 100, "from_value": 0, "to_value": 1})
    };
    for offset in [-2033, 2032] {
        let message = refused(gradient(offset), &[]);
        assert!(
            message.contains("invalid field from_coordinate"),
            "{message}"
        );
    }
    let registries = registries(&[], json!({}));
    for offset in [-2032, 2031] {
        assert!(registries.function(&gradient(offset), SETTINGS, 0).is_ok());
    }
}

#[test]
fn malformed_functions_are_errors() {
    let noise =
        |xz: Value| json!({"type": "noise", "noise": "test:noise", "xz_scale": xz, "y_scale": 1});
    let upscale = |mode: &str, size: u32, input: Value| {
        let axis = json!({"mode": mode, "cell_size": size});
        json!({"type": "upscale", "x": axis, "y": axis, "z": axis, "input": input})
    };
    let linear = |input| upscale("interpolate_linear", 4, input);
    let gradient = |from: i32, to: Value| {
        json!({"type": "gradient", "axis": "x", "from_coordinate": from, "to_coordinate": to,
               "from_value": 0, "to_value": 1})
    };
    for (function, message) in [
        (json!(true), "unreadable"),
        (json!(2.0e7), "out of bounds"),
        (json!({"input": 1}), "without a type"),
        (json!({"type": "nope"}), "type: minecraft:nope"),
        (json!({"type": "test:add"}), "type: test:add"),
        (json!({"type": "sqrt", "input": 1}), "unsupported"),
        (json!({"type": "domain_warp"}), "unsupported"),
        (json!({"type": "abs"}), "missing field input"),
        (noise(json!("1")), "invalid field xz_scale"),
        (
            json!({"type": "shift_a", "noise": "test:none"}),
            "unknown noise",
        ),
        (
            json!({"type": "clamp", "input": 1, "min": 1, "max": 0}),
            "invalid field max",
        ),
        (gradient(3, json!(3)), "invalid field to_coordinate"),
        (
            gradient(3, json!({"above_bottom": 1})),
            "invalid field to_coordinate",
        ),
        (
            json!({"type": "interval_select", "input": 0, "thresholds": [1, 0], "functions": [1, 2, 3]}),
            "invalid field thresholds",
        ),
        (
            json!({"type": "interval_select", "input": 0, "thresholds": [], "functions": [1, 2]}),
            "invalid field functions",
        ),
        (
            json!({"type": "find_top_surface", "density": 1, "upper_bound": 1, "lower_bound": 0, "cell_height": 0}),
            "invalid field cell_height",
        ),
        (
            json!({"type": "spline", "spline": {"coordinate": 0, "points": []}}),
            "spline",
        ),
        (
            upscale("interpolate_linear", 0, json!(1)),
            "invalid field x",
        ),
        (
            upscale("interpolate_cubic", 4, json!(1)),
            "unsupported interpolation",
        ),
        (linear(linear(noise(json!(1)))), "under another upscale"),
    ] {
        let error = refused(function.clone(), &[]);
        assert!(error.contains(message), "{function}: {error}");
    }
}

#[test]
fn incomplete_settings_and_registries_are_errors() {
    let registries = registries(&[], json!({"temperature": 0}));
    let error = registries.router(SETTINGS, 0).unwrap_err().to_string();
    assert!(error.contains("noise_router without vegetation"), "{error}");
    let error = registries.router("test:none", 0).unwrap_err().to_string();
    assert!(
        error.contains("unknown noise settings: test:none"),
        "{error}"
    );
    let error = Registries::from_entries(&json!({})).unwrap_err();
    assert!(error.to_string().contains("missing registry"));
    // An endlessly nested text stops at JSON parsing.
    let deep = "[".repeat(100_000);
    let entries = json!({"worldgen/density_function": {"test:deep": deep}});
    let error = Registries::from_entries(&entries).unwrap_err();
    assert!(error.to_string().contains("unreadable JSON"), "{error}");
}
