//! Parses every `.ls` and summarises the functions and properties the game uses.
use resafe97::lingo::parse;
use std::collections::BTreeMap;

type Uses = BTreeMap<String, usize>;

fn main() {
    let root = std::env::args().nth(1).unwrap_or("../extracted/decomp".into());
    let (mut ok, mut bad, mut uses, mut own) = (0, 0, Uses::new(), Uses::new());
    for d in std::fs::read_dir(root).unwrap().flatten() {
        for f in std::fs::read_dir(d.path()).unwrap().flatten() {
            let p = f.path();
            if p.extension().map_or(true, |e| e != "ls") { continue }
            let text: String = std::fs::read(&p).unwrap().iter().map(|&b| b as char).collect();
            match parse::script(&text, (1, 0), "") {
                Ok(s) => {
                    ok += 1;
                    for h in &s.handlers {
                        *own.entry(h.name.to_lowercase()).or_default() += 1;
                        let dbg = format!("{:?}", h.body);
                        for (tag, end) in [("Call(\"", '"'), ("The(\"", '"')] {
                            for part in dbg.split(tag).skip(1) {
                                let n = part.split(end).next().unwrap();
                                let of = if tag == "The(\"" {
                                    let r = &part[n.len()..];
                                    let k = r.trim_start_matches("\", Some(");
                                    if r.starts_with("\", None") { "" } else { k.split(['(', ' ']).next().unwrap_or("") }
                                } else { "()" };
                                *uses.entry(format!("{n} {of}")).or_default() += 1;
                            }
                        }
                    }
                }
                Err(e) => { bad += 1; println!("{}: {e}", p.display()) }
            }
        }
    }
    println!("{ok} scripts OK, {bad} with errors");
    let list: Vec<String> = uses.iter().filter(|(k, _)| !k.ends_with("()") || !own.contains_key(k.trim_end_matches(" ()"))).map(|(k, n)| format!("{k}:{n}")).collect();
    println!("{}", list.join(" | "));
}
