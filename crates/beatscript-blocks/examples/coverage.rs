//! How much of each dumped program is modelled (not raw), and does it round-trip.
use beatscript_blocks::generated::PieceKind;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("target/blocks-dump".into());
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    let (mut tot_stmt, mut tot_raw) = (0, 0);
    for p in paths {
        let src = std::fs::read_to_string(&p).unwrap();
        let env = beatscript_blocks::env::env();
        let want = djlive::format::format(&src, &env).unwrap();
        let ws = match beatscript_blocks::Workspace::from_text(&src) { Ok(w) => w, Err(e) => { println!("{}: ERR {e}", p.display()); continue } };
        let t = ws.tree();
        let live = t.live();
        let stmts: Vec<_> = live.iter().filter(|id| t.get(**id).is_statement() && t.get(**id).kind != PieceKind::Comment).collect();
        let raws: Vec<_> = stmts.iter().filter(|id| t.get(***id).kind == PieceKind::Raw).collect();
        tot_stmt += stmts.len(); tot_raw += raws.len();
        let same = ws.to_text() == want;
        let cid_ok = ws.cid() == beatscript_blocks::env::cid_of(&src).unwrap_or_default();
        println!("{:<45} stmts {:>3} raw {:>3} text {} cid {}", p.file_name().unwrap().to_string_lossy(), stmts.len(), raws.len(), if same {"ok"} else {"DIFF"}, if cid_ok {"ok"} else {"DIFF"});
        if std::env::var("SHOW_RAW").is_ok() { for r in raws { println!("    RAW {}", t.get(**r).text.lines().next().unwrap_or("")); } }
    }
    println!("total statements {tot_stmt}, raw {tot_raw}");
}
