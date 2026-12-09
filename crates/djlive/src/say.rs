//! Spoken samples (docs/beatscript/ext-say.md): `sample NAME from say "words" [seed=N] [voice=V]` names a short spoken clip
//! the way `sample NAME from "sha256:..."` names a file, and `row: clip NAME [pattern] [crop=..] [gain=] [fade=] [route=vocoder]`
//! places it, as it places any sample.
//!
//! The clip is made from the text by a speech model (Phonon 31M, Apache-2.0, `crates/beatscript-speech`), ahead of playback,
//! and cached by a hash of everything that makes it (the model's revision, the voice's file, the text, the seed, the
//! settings). This module is the language's half: the voices a program may name, the defaults, the canonical form and the
//! checks. It is pure: it holds no model, no file and no network. Nothing here is in the CID of a program without a `say`.
//!
//! The voices are Gradium's (`gradium/phonon-voices`, Apache-2.0), pinned by the SHA-256 of each embedding file at the
//! revision in [`VOICES_REVISION`]; a name here is a word a program says, so the table never renames one.

use crate::ast::{Param, ParamValue, SayDecl};
use crate::diag::Diagnostic;
use djengine::json::JsonValue;

/// The voices' repository and revision (Hugging Face `gradium/phonon-voices`).
pub const VOICES_REPO: &str = "gradium/phonon-voices";
pub const VOICES_REVISION: &str = "0ee17205f254b5abc43b266c8a0f215565c352f7";
/// The voice a `say` with no `voice=` speaks in, and the seed of one with no `seed=`. The canonical form writes both.
pub const DEFAULT_VOICE: &str = "easton";
pub const DEFAULT_SEED: u64 = 1;
/// The longest text a spoken sample holds, in characters: a shout or a line, not a speech (the model splits longer text into
/// sentences, each one more chance for the take to differ between machines).
pub const MAX_TEXT: usize = 200;
/// The params a `say` takes.
pub const PARAMS: [&str; 2] = ["seed", "voice"];
/// The engine's input strips spoken clips play on: [`STRIP`] heard, [`VOX_STRIP`] muted (the vocoder taps a strip before its
/// fader) and the vocoder's modulator, by the name [`MODULATOR`], where a `row: clip` says `route=vocoder`.
pub const STRIP: &str = "speech";
pub const VOX_STRIP: &str = "speech-vox";
pub const MODULATOR: &str = "input:speech-vox";
/// The longest cycle a spoken clip's step pattern is read over, in bars (`<x ~>` is 2; an alternation of alternations more).
pub const MAX_CYCLE: usize = 16;

/// One voice: the name a program writes, Gradium's voice id, the SHA-256 of `voices/<id>.safetensors`, its locale and kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    pub name: &'static str,
    pub id: &'static str,
    pub sha256: &'static str,
    pub locale: &'static str,
    pub kind: &'static str,
}

const fn v(name: &'static str, id: &'static str, sha256: &'static str, locale: &'static str, kind: &'static str) -> Voice {
    Voice { name, id, sha256, locale, kind }
}

/// Every English voice of `gradium/phonon-voices` at [`VOICES_REVISION`] (Phonon 31M speaks English only): 25 catalogue voices
/// and 12 characters. A character's name is its first word, lower-cased (`azgorath`, `snowqueen`).
pub const VOICES: [Voice; 37] = [
    v("zoey", "NbpkqMVS3CJeq2j8", "97c7f8c253413574406ab80dd23f49c3ebb2517163b00a9bf86b9c4cf43e7e23", "en-us", "female"),
    v("juniper", "NIWIOv5vTi5eRMj8", "444378eb06b7c492b86e8fc7d13e4db1a3c0cf3e68891a960bf6f0a41a13ef35", "en-us", "female"),
    v("everly", "vjFyp2BcCyTlUmYb", "958ea94da14f46dd48c7f64adac11ed2ad2aa45f7ccd165dfebab5272664402e", "en-us", "female"),
    v("harper", "4SZHfMpw-p46Ywgs", "6b3da6e2d796a20c51af892c482bd6509fb88267a221aff83c870843dee2a123", "en-us", "female"),
    v("hadley", "bXwrkHhURL1VFJdG", "a879938aa9a2df0a8220bdadef88137929f71e887bd91e7db205bd5fa11661d2", "en-us", "female"),
    v("delia", "nGzMHMPAWGaJFHOo", "a0c3dcb91b2247eca56536be9ae8e8becc1c807b1136c5fe101552d6a155b24a", "en-us", "female"),
    v("easton", "LMDIYE0Oa377Qh6Z", "45c582673cb20edb04ddcca2b5a8865ddfb0a82599efadb269021e87d20fbdd4", "en-us", "male"),
    v("micah", "40QrMVgAxFiUnP9f", "0de1098d1051686a138d068e83ff09deb5053328bc74ec9541a1fdb90bfc24da", "en-us", "male"),
    v("trevor", "0zLApsZfVLLNaEGl", "dc1341c8937af5534e6bbcc5c0fc5e7c10312229b59061228074f93683fe2261", "en-us", "male"),
    v("russell", "_6Aslh2DxfmnRLmP", "beae9e4030efce0a935fcb0f807dc0784d598bcaa87ad4aacb047436b1eaa411", "en-us", "male"),
    v("preston", "qIxlZ7Ei8KvWlyQH", "6e04b84d3ae8751b22bca0a4f63936f9cb648f4f2182b2d0788071ea1c0b68a1", "en-us", "male"),
    v("miles", "d9XCyhjo4JhkHF1d", "eab20e4f159b48cfbc01b1885804e24f681f80e7a64f909182763a4e3361bee8", "en-us", "male"),
    v("maeve", "6PWnV0Nq4wu7RVBT", "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844", "en-gb", "female"),
    v("freya", "GgfEkEJtxZR7gnpy", "eb3cd47418349e618408c16bea7153988b3ad04b41a6033039dd474a9a4dcd23", "en-gb", "female"),
    v("pippa", "uem82D50GRv2Dwma", "d41a8f01d6e33450f1ce062d332914da10beee99e585dab531750706f187c48a", "en-gb", "female"),
    v("elodie", "y9bQqIDnyxwqK01t", "21eade9d83b2e66b9364e1b6cd999a3a6704c000a71f27f34e05ace5cdfd58bb", "en-gb", "female"),
    v("imogen", "gDT1nz7Ie36ZhL-C", "1980ab3c35fa98a25b5f3b5e643fd852e14ca8a12a4a26b06aaf1abf2a8c68b1", "en-gb", "female"),
    v("lottie", "m9MxpY6IUGXtWp76", "a906ebf17e43fded12b3d6bd077abb2df33bc86eff51c1beeb82e5d416527db3", "en-gb", "female"),
    v("alfie", "X6NceqF285Gr04gb", "4de75497fff3030168e8aa6dca23ffeb332b1bc8c25d0bf3507ceadac953ae9c", "en-gb", "male"),
    v("hugh", "YyKcxPG7iIgS3jsK", "3169d74b47a54d1eb15e4c243f56393abe9fe90c7e1c308ecf96ee67618b152a", "en-gb", "male"),
    v("edwin", "zUCxzrOrugTSis03", "ff1d0735b8b45710462b1d1f846da040f970c6eb62c7c2f36dbfb8e5bde74f1e", "en-gb", "male"),
    v("spencer", "JOW0vchyswkQUMDS", "cc9ac1107b0ffce282374a19beb7bfa95847724e6b7afbac991b4ae4277d5e6d", "en-gb", "male"),
    v("toby", "dME3IWyZBvmh1n1q", "09ab315c7f4b72b4d71e66cb756184cedfb1f14d222d096e115bf95bfe7b29dc", "en-gb", "male"),
    v("teddy", "Zn7g6NxLqXlJb7Qi", "baea0ea9506f3237a5ebfc61afb7c72dbd189c5603b199ef42fbb00dbda379e0", "en-gb", "male"),
    v("bryony", "gfP44RlHwr2kEwk7", "bcc207a73b7885e45b49ab633d3377a10158292e3a7cef9cd6764ad107f1cb9b", "en-gb", "female"),
    v("silas", "xPDpsV3F592srkjA", "a09f615b0084980ebc4076d71550bf73ccd8d4df076bbbee4a9beb523a1379d9", "characters", "character"),
    v("morwenna", "nOykTmcH9ydsGGIc", "2ff2db91e70648623df8d42c0dcd7c336b2f14cb4362d602a20f292a4d862154", "characters", "character"),
    v("mortlake", "lX3LavMNdlIbgEHH", "d3f9429205e5906dcd3c78edaf7c9d5148c7e389e34c82c86f72f154adb5d923", "characters", "character"),
    v("azgorath", "dGyGDKo2osj7h3s7", "83900e020c14946426614c6553c5a138ba6277e1aaa69832223bd0f0f8b73893", "characters", "character"),
    v("fennick", "cXoIXJ2llS8S0WOW", "a05944e4c69d61d10d66f689175ba0b081930df2d77b22f04d00ac40d3d69ecb", "characters", "character"),
    v("thing", "GXaSqMEmOg12OIYb", "bfa37bac98aefbb9de80f792c47d01a0f9e3b94e73776169040c249c8b722759", "characters", "character"),
    v("vyrmathrax", "xO8xQo3BrB8FuI6J", "63ab4b15427844a804480a1603774262e8903dee33cb279e2749860dbfaedd10", "characters", "character"),
    v("grub", "cYtsRSxV5q9IMehn", "b30fa847686ec1eb6be8c5bea4b6a5c5076ea66c3ff053cf98210a155d8aad1e", "characters", "character"),
    v("aldric", "gSgG5Tor0GPEnqzC", "a83430cc022b85c83753f859f9e44f406651646dab994fced8ef7a9a88005971", "characters", "character"),
    v("snowqueen", "NIWoEurJHMJjyUTe", "bc8a8fcb95bb4f32d2d4376aa69d81b186b3ba2f8e9b6cb6a403b2b194590e85", "characters", "character"),
    v("bramwell", "y2eiKxtQo2B67deU", "b3cea6789aeb58822af16ba08c4e5105d7febb840dcb67b47f426c19d1a8f209", "characters", "character"),
    v("godmother", "QXNr0SvkukLB4wPq", "f390c09f5e279c0f2171995a534b92f5ca5c83443906879da68fc27445f89d89", "characters", "character"),
];

/// The voice a program names, if there is one by that name.
pub fn voice(name: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.name == name)
}

/// What a spoken sample is: everything that makes its audio, from the text of the program. The model and the settings are
/// the host's, pinned in `crates/beatscript-speech`, and go into the clip's cache key there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spoken {
    pub name: String,
    pub text: String,
    pub voice: &'static Voice,
    pub seed: u64,
}

impl Spoken {
    /// The fields a `speech play` call carries (the render's and a host's input).
    pub fn json(&self) -> Vec<(&'static str, JsonValue)> {
        vec![
            ("sample", JsonValue::str(self.name.clone())),
            ("text", JsonValue::str(self.text.clone())),
            ("voice", JsonValue::str(self.voice.name)),
            ("seed", JsonValue::int(self.seed as i64)),
        ]
    }
}

/// The params as the canonical form writes them: every one, defaults filled in, sorted by name (`seed=1 voice=easton`).
pub fn canonical_params(d: &SayDecl) -> String {
    let mut seed = DEFAULT_SEED.to_string();
    let mut voice = DEFAULT_VOICE.to_string();
    for p in &d.params {
        match (p.name.text.as_str(), &p.value) {
            ("seed", ParamValue::Num(n)) => seed = crate::print::numn(n),
            ("voice", ParamValue::Word(w)) => voice = w.text.clone(),
            ("seed", v) | ("voice", v) => {
                let t = crate::print::param(&Param { span: p.span, name: p.name.clone(), value: v.clone() });
                let (k, rest) = t.split_once('=').unwrap_or(("", t.as_str()));
                if k == "seed" {
                    seed = rest.to_string();
                } else {
                    voice = rest.to_string();
                }
            }
            _ => {}
        }
    }
    format!("seed={seed} voice={voice}")
}

/// A `say` checked: the voice is one of [`VOICES`], the seed a whole number, the text one line of at most [`MAX_TEXT`]
/// characters with something to say. Errors go to `diags`; None when there was one.
pub fn spoken(d: &SayDecl, diags: &mut Vec<Diagnostic>) -> Option<Spoken> {
    let before = diags.len();
    let text = d.text.text.trim().to_string();
    if !text.chars().any(char::is_alphanumeric) {
        diags.push(Diagnostic::error(d.text.span, "a spoken sample needs words to say").help("sample hey from say \"hands up\" voice=easton"));
    } else if text.chars().count() > MAX_TEXT {
        diags.push(Diagnostic::error(d.text.span, format!("a spoken sample is a shout or a line: at most {MAX_TEXT} characters, this is {}", text.chars().count())).help("split it into two samples and place each where it goes"));
    } else if text.contains('\n') {
        diags.push(Diagnostic::error(d.text.span, "a spoken sample is one line").help("split it into two samples"));
    }
    let (mut voice_v, mut seed) = (voice(DEFAULT_VOICE).expect("the default voice is in the table"), DEFAULT_SEED);
    let mut seen: Vec<&str> = Vec::new();
    for p in &d.params {
        let key = p.name.text.as_str();
        if seen.contains(&key) {
            diags.push(Diagnostic::error(p.name.span, format!("`{key}` is said twice on this sample")));
            continue;
        }
        seen.push(key);
        match (key, &p.value) {
            ("voice", ParamValue::Word(w)) => match voice(&w.text) {
                Some(v) => voice_v = v,
                None => {
                    let mut e = Diagnostic::error(w.span, format!("`{}` is not a voice of the speech model", w.text)).found(format!("`{}`", w.text));
                    e = match crate::parse::nearest(&w.text, VOICES.iter().map(|v| v.name)) {
                        Some(n) => e.help(format!("did you mean `voice={n}`? (the voices: docs/beatscript/ext-say.md)")),
                        None => e.help("voice=easton, voice=lottie, voice=azgorath ... (every voice: docs/beatscript/ext-say.md)"),
                    };
                    diags.push(e);
                }
            },
            ("seed", ParamValue::Num(n)) if n.value.is_finite() && n.value.fract() == 0.0 && (0.0..=4_294_967_295.0).contains(&n.value) => seed = n.value as u64,
            ("seed", _) => diags.push(Diagnostic::error(p.span, "a seed is a whole number, 0 to 4294967295").help("seed=7")),
            ("voice", _) => diags.push(Diagnostic::error(p.span, "a voice is a name").help("voice=lottie")),
            _ => {
                let mut e = Diagnostic::error(p.name.span, format!("`{key}` is not a param of a spoken sample")).expected(&PARAMS).found(format!("`{key}`"));
                if let Some(n) = crate::parse::nearest(key, PARAMS) {
                    e = e.help(format!("did you mean `{n}=`?"));
                }
                diags.push(e);
            }
        }
    }
    (diags.len() == before).then(|| Spoken { name: d.name.text.clone(), text, voice: voice_v, seed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_table_is_sorted_out() {
        let mut names: Vec<&str> = VOICES.iter().map(|v| v.name).collect();
        let n = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), n, "every name once");
        for v in VOICES {
            assert!(v.name.bytes().all(|b| b.is_ascii_lowercase()), "a voice's name is one lower-case word: {}", v.name);
            assert_eq!(v.sha256.len(), 64);
            assert!(v.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        assert!(voice(DEFAULT_VOICE).is_some());
    }
}
