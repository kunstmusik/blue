//! Replacing one Machine's private instruments in a running pass.
//!
//! The engine refuses a host compile while a metered or live-mixer pass
//! performs, so the pass compiles for itself: a helper instrument in the
//! engine orchestra runs `compileorc` on a probe copy of the new bodies,
//! starts each probe long enough for its initialization, and compiles the
//! replacement only when all of them initialized. Nothing here is written to
//! a project or an exported CSD.
use super::{EnginePlan, ProjectDocument};
use crate::project::{
    BlueData, MachineTextChange, MachineTextField,
    csd::{CompiledVoice, runs_once},
    instrument::GenericInstrument,
    opcode::{InactiveSpan, Opcode, active_code, active_code_with_spans, apply_private_renames},
    score::machine::ownership::{MachineSite, MachineSource},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::DefaultHasher},
    fmt::Write,
    hash::{Hash, Hasher},
};

/// Orchestra the engine compiles beside a pass that has Machines.
const HELPER: &str = r#"
gkBlueApplyReady init 0

instr BlueEngineApply
Sprobe strget p4
Scommit strget p5
gkBlueApplyReady init 0
iBlueResult compileorc Sprobe
if iBlueResult == 0 then
schedule "BlueEngineApplyCommit", p8, 0.1, Scommit, p6, p7
else
prints "BLUE APPLY %d REJECTED\n", p7
endif
turnoff
endin

instr BlueEngineApplyCommit
Scommit strget p4
iBlueFailed = p5 - i(gkBlueApplyReady)
if iBlueFailed == 0 then
iBlueResult compileorc Scommit
prints "BLUE APPLY %d RESULT %d\n", p6, iBlueResult
else
prints "BLUE APPLY %d INIT %d\n", p6, iBlueFailed
endif
turnoff
endin
"#;

/// The authored form of everything a Machine compiles into a pass. Values
/// that a running pass takes through channels are not part of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Source {
    body: (String, String, String),
    shared: [(String, String); 3],
    controls: Vec<String>,
    output: String,
}

impl Source {
    fn of(template: &GenericInstrument, output: &str) -> Self {
        // Base zero is a comparison convention. The actual channel offset
        // depends on preceding instruments, so retain authored text too.
        let expand = |text: &str| (text.to_owned(), template.expand_controls(text, 0));
        // A BlueX7 body is generated from its voice, whose edits are controls.
        let body = if template.blue_x7.is_some() {
            Default::default()
        } else {
            let (raw, expanded) = expand(&template.text);
            (raw, expanded, template.opcodes.render())
        };
        Self {
            body,
            shared: [
                expand(&template.always_on),
                expand(&template.global_orc),
                expand(&template.global_sco),
            ],
            controls: template
                .parameters()
                .iter()
                .map(|p| p.name.clone())
                .collect(),
            output: output.to_owned(),
        }
    }
}

/// Read-only comparison for a Machine editor. This is neither a compiled
/// instrument nor permission to publish one.
#[derive(Debug, PartialEq, Eq)]
pub struct MachineAudioSource {
    document: String,
    target: String,
    source: Source,
}

impl MachineAudioSource {
    pub fn matches(&self, plan: &EnginePlan) -> bool {
        self.document == plan.document
            && plan
                .machine_code
                .machines
                .get(&self.target)
                .is_some_and(|voice| voice.source == self.source)
    }
}

impl ProjectDocument {
    /// Compare private instrument text before committing it. Keep the same
    /// control expansion, private opcodes and output mode as the live plan.
    /// Score generation and comments do not define the instrument.
    pub fn machine_audio_source(
        &self,
        target: &str,
        drafts: &[MachineTextChange],
    ) -> Option<MachineAudioSource> {
        let (template, output) = self.machine_source(target)?;
        let source = if drafts.is_empty() {
            Source::of(template, output)
        } else {
            let mut edited = template.clone();
            for draft in drafts {
                let field = match draft.field {
                    MachineTextField::InstrumentText => &mut edited.text,
                    MachineTextField::AlwaysOn => &mut edited.always_on,
                    MachineTextField::GlobalOrc => &mut edited.global_orc,
                    MachineTextField::GlobalSco => &mut edited.global_sco,
                    _ => continue,
                };
                field.clone_from(&draft.value);
            }
            Source::of(&edited, output)
        };
        Some(MachineAudioSource {
            document: self.document_id().to_owned(),
            target: target.to_owned(),
            source,
        })
    }
}

/// Project settings that only a pass's start applies.
#[derive(Clone, Debug, Default, PartialEq)]
struct Startup {
    code: [String; 3],
    opcodes: String,
    audio: [String; 4],
    mixer: (bool, Vec<String>, Vec<String>),
}

impl Startup {
    /// Time for two control blocks, or the usual wait when that is longer.
    fn two_blocks(&self) -> f64 {
        let number =
            |text: &str, or: f64| text.trim().parse().ok().filter(|n| *n > 0.).unwrap_or(or);
        (2. * number(&self.audio[1], 1.) / number(&self.audio[0], 44_100.)).max(0.02)
    }

    fn of(data: &BlueData) -> Self {
        let p = &data.properties;
        let names = |channels: &[crate::project::mixer::Channel]| {
            channels.iter().map(|c| c.name.clone()).collect()
        };
        Self {
            code: [
                data.global_orc.clone(),
                data.global_sco.clone(),
                data.tables.clone(),
            ],
            opcodes: data.opcodes.render(),
            audio: [
                p.sample_rate.clone(),
                p.ksmps.clone(),
                p.channels.clone(),
                format!("{}:{}", p.use_zero_db, p.zero_db),
            ],
            mixer: (
                data.mixer.enabled,
                names(&data.mixer.sources),
                names(&data.mixer.subs),
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct Voice {
    id: String,
    /// The instrument as compiled from the project.
    compiled: String,
    /// The same instrument as the engine has it, under its UDO names.
    sent: String,
}

/// A definition the engine holds, with the names its calls resolved to.
#[derive(Clone, Debug)]
struct Held {
    opcode: Opcode,
    calls: Vec<(String, String)>,
    name: String,
}

#[derive(Clone, Debug)]
struct Machine {
    source: Source,
    voices: Vec<Voice>,
    /// Parameter and channel of each private control.
    channels: Vec<(String, String)>,
    held: Vec<Held>,
}

impl Machine {
    /// The instruments and definition names the engine holds.
    fn state(&self) -> (Vec<String>, Vec<String>) {
        (
            self.voices.iter().map(|v| v.sent.clone()).collect(),
            self.held.iter().map(|h| h.name.clone()).collect(),
        )
    }
}

/// What a pass was given for its Machines.
#[derive(Clone, Debug, Default)]
pub(super) struct MachineCode {
    startup: Startup,
    udos: Vec<Opcode>,
    machines: HashMap<String, Machine>,
}

impl MachineCode {
    pub(super) fn new(
        data: &BlueData,
        document: &str,
        sites: &[MachineSite<'_>],
        voices: &[CompiledVoice],
        channels: &[(String, String, String)],
        udos: &[Opcode],
    ) -> Self {
        let mut machines = HashMap::new();
        for site in sites {
            let MachineSource::Placement(id) = site.source else {
                continue;
            };
            let target = format!("placement:{}", id.score_target_id(document));
            let voices: Vec<_> = voices
                .iter()
                .filter(|v| site.compiled(v.site.machine, v.site.placement))
                .map(|v| Voice {
                    id: v.id.clone(),
                    compiled: v.block.clone(),
                    sent: v.block.clone(),
                })
                .collect();
            if voices.is_empty() || site.output() == "SCORE" {
                continue;
            }
            let channels = channels
                .iter()
                .filter(|(owner, ..)| *owner == target)
                .map(|(_, parameter, channel)| (parameter.clone(), channel.clone()))
                .collect();
            let held = udos
                .iter()
                .map(|opcode| Held {
                    opcode: opcode.clone(),
                    calls: calls(opcode, udos)
                        .map(|name| (name.to_owned(), name.to_owned()))
                        .collect(),
                    name: opcode.name().to_owned(),
                })
                .collect();
            machines.insert(
                target,
                Machine {
                    source: Source::of(site.template(), site.output()),
                    voices,
                    channels,
                    held,
                },
            );
        }
        Self {
            startup: Startup::of(data),
            udos: udos.to_vec(),
            machines,
        }
    }
}

/// The definitions of `udos` that `opcode` calls.
fn calls<'a>(opcode: &'a Opcode, udos: &'a [Opcode]) -> impl Iterator<Item = &'a str> {
    udos.iter()
        .map(Opcode::name)
        .filter(move |name| *name != opcode.name() && mentions(opcode.code(), name))
}

fn mentions(code: &str, name: &str) -> bool {
    words(code).any(|word| word == name)
}

/// The names in `code` outside strings and comments. A number written
/// against a name is left off.
fn words(code: &str) -> impl Iterator<Item = String> {
    let code = active_code(code);
    let words: Vec<_> = code
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(|word| word.trim_start_matches(|c: char| c.is_ascii_digit()))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    words.into_iter()
}

/// Opcodes a trial start must not run beside `runs_once`: they write files,
/// reconfigure or start instruments, or act on the performance. An effect may
/// open its file again in a trial, since it is the same effect that writes it.
const NOT_TRIED: &[&str] = &[
    "cpuprc",
    "fiopen",
    "ficlose",
    "fout",
    "foutk",
    "fprintks",
    "dumpk",
    "dumpk2",
    "dumpk3",
    "dumpk4",
    "ftsave",
    "ftsavek",
    "ftaudio",
    "hdf5write",
    "imagesave",
    "pvsfwrite",
    "massign",
    "maxalloc",
    "mute",
    "pgmassign",
    "prealloc",
    "schedkwhennamed",
    "schedulek",
    "schedwhen",
    "subinstr",
    "subinstrinit",
];

/// The macros Csound defines itself.
const CONSTANTS: &[&str] = &[
    "M_E",
    "M_LOG2E",
    "M_LOG10E",
    "M_LN2",
    "M_LN10",
    "M_PI",
    "M_PI_2",
    "M_PI_4",
    "M_1_PI",
    "M_2_PI",
    "M_2_SQRTPI",
    "M_SQRT2",
    "M_SQRT1_2",
];

fn identifier(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    &text[..end.unwrap_or(text.len())]
}

/// Whether the project's code can give the Csound constant `name` other text.
fn redefined(project: &str, name: &str) -> bool {
    project.contains("#include")
        || project.contains(&format!("macro:{name}"))
        || project.split('#').skip(1).any(|rest| {
            let rest = rest.trim_start();
            (rest.strip_prefix("define"))
                .or_else(|| rest.strip_prefix("undef"))
                .is_some_and(|rest| identifier(rest.trim_start()) == name)
        })
}

/// Whether `code` expands a macro other than an untouched Csound constant.
/// Macros are expanded in strings too, and project macros reach a compile
/// made inside the performance, where their text can be anything.
fn uses_macros(code: &str, project: &str) -> bool {
    let mut strings = Vec::new();
    let active = active_code_with_spans(code, |span, kind| {
        if matches!(kind, InactiveSpan::Literal) {
            strings.push(&code[span]);
        }
    });
    strings.push(&active);
    strings.iter().any(|text| {
        text.split('$').skip(1).any(|rest| {
            let name = identifier(rest);
            name.starts_with(|c: char| c.is_alphabetic() || c == '_')
                && (!CONSTANTS.contains(&name) || redefined(project, name))
        })
    })
}

/// The name declared by each `name@global` in `code`.
fn typed_globals(code: &str) -> Vec<String> {
    let code = active_code(code);
    let mut parts: Vec<_> = code.split("@global").collect();
    parts.pop();
    parts
        .into_iter()
        .filter_map(|before| {
            let before = before.trim_end_matches(['[', ']']);
            let name = before
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()?;
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

/// The global variables that `code` names: those Csound spells with `g`, and
/// those `typed` declares.
fn globals<'a>(
    code: impl IntoIterator<Item = &'a str>,
    typed: &HashSet<String>,
) -> BTreeSet<String> {
    // Opcodes spelled like a global variable.
    const OPCODES: &[&str] = &[
        "gain",
        "gainslider",
        "gauss",
        "gaussi",
        "gaussk",
        "gausstrig",
    ];
    code.into_iter()
        .flat_map(words)
        .filter(|word| {
            typed.contains(word)
                || (word.strip_prefix('g'))
                    .is_some_and(|rest| rest.starts_with(['a', 'i', 'k', 'S', 'f', 'w']))
                    && !OPCODES.contains(&word.as_str())
        })
        .collect()
}

/// The lines of the orchestra in `csd` outside every instrument and UDO. They
/// define their globals before any instrument compiles.
fn top_level(csd: &str) -> String {
    let orchestra = csd
        .split_once("<CsInstruments>")
        .map_or("", |(_, rest)| rest);
    let orchestra = orchestra
        .split("</CsInstruments>")
        .next()
        .unwrap_or_default();
    let mut inside = false;
    let mut top = String::new();
    for line in active_code(orchestra).lines() {
        match line.split_whitespace().next() {
            Some("instr" | "opcode") => inside = true,
            Some("endin" | "endop") => inside = false,
            _ if !inside => {
                top.push_str(line);
                top.push('\n');
            }
            _ => {}
        }
    }
    top
}

/// Why `code`, an instrument body or a UDO body, can't be sent on its own.
/// `project` is the whole program it would join.
fn unsendable(code: &str, project: &str) -> Option<String> {
    if uses_macros(code, project) {
        return Some("The instrument uses a macro, which can't be checked.".into());
    }
    let active = active_code(code);
    if active.split('#').skip(1).any(|rest| {
        let rest = rest.trim_start();
        [
            "define", "undef", "include", "ifdef", "ifndef", "else", "end",
        ]
        .iter()
        .any(|directive| rest.starts_with(directive))
    }) {
        return Some("The instrument has a preprocessor directive.".into());
    }
    words(code).find_map(|word| {
        if ["instr", "endin", "opcode", "endop"].contains(&word.as_str()) {
            Some(format!(
                "The instrument has its own {word}, which would change other code."
            ))
        } else if runs_once(&word) || NOT_TRIED.contains(&word.as_str()) {
            Some(format!(
                "The instrument runs {word}, which can't be tried safely."
            ))
        } else {
            None
        }
    })
}

/// Why the notes of `score` can't be left to new instruments of `ids`. The
/// engine no longer finds a held note of a replaced instrument, so neither an
/// `i-` event nor a tie reaches it.
fn holds_notes(score: &str, ids: &[&str]) -> Option<String> {
    let refuse = || {
        Some("The Score holds or turns off notes, which a replaced instrument loses.".to_owned())
    };
    // A plan's clock already refuses macros, directives, block comments and
    // continued lines in a Score, so each line stands alone.
    for line in score.lines() {
        let line = line.split(';').next().unwrap_or_default();
        let line = line.split("//").next().unwrap_or_default().trim();
        if !line.starts_with('i') {
            continue;
        }
        let mut rest = line[1..].trim_start();
        let mut field = || {
            let end = match rest.chars().next()? {
                '[' => rest.find(']').map_or(rest.len(), |at| at + 1),
                '-' if rest[1..].starts_with('"') => {
                    rest[2..].find('"').map_or(rest.len(), |at| at + 3)
                }
                '"' => rest[1..].find('"').map_or(rest.len(), |at| at + 2),
                _ => rest.find(char::is_whitespace).unwrap_or(rest.len()),
            };
            let (field, after) = rest.split_at(end);
            rest = after.trim_start();
            Some(field)
        };
        let number = match field() {
            // A quoted name is never one of the numbered instruments, unless
            // it spells a number.
            Some(name) if name.trim_start_matches('-').starts_with('"') => {
                if name.trim_matches(['"', '-']).parse::<f64>().is_err() {
                    continue;
                }
                return refuse();
            }
            Some(field) => match field.parse::<f64>() {
                Ok(number) => number,
                Err(_) => return refuse(),
            },
            None => return refuse(),
        };
        if !ids.iter().any(|id| id.parse() == Ok(number.abs().trunc())) {
            continue;
        }
        let _start = field();
        if number.is_sign_negative()
            || field().is_some_and(|duration| {
                !duration.parse::<f64>().is_ok_and(|d| !d.is_sign_negative())
            })
        {
            return refuse();
        }
    }
    None
}

/// One Machine's new instruments, ready for a running pass.
#[derive(Clone, Debug)]
pub struct MachineReplacement {
    target: String,
    request: u64,
    /// Compiled and initialized before anything is replaced.
    pub probe: String,
    /// The replacement, compiled whole.
    pub commit: String,
    pub probes: usize,
    /// Seconds for every probe to initialize before the replacement.
    delay: f64,
    udos: String,
    /// The Machine as the pass had it when this was built.
    replaces: (Vec<String>, Vec<String>),
    machine: Machine,
}

impl MachineReplacement {
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The instruments replaced.
    pub fn instruments(&self) -> impl Iterator<Item = &str> {
        self.machine.voices.iter().map(|v| v.id.as_str())
    }

    /// The text the helper instrument compiles with. `probe` and `commit`
    /// name files holding those fields.
    pub fn event(&self, probe: &str, commit: &str) -> String {
        // Score strings read backslash escapes.
        let [probe, commit] =
            [probe, commit].map(|path| path.replace('\\', "\\\\").replace('"', "\\\""));
        format!(
            "i \"BlueEngineApply\" 0 0.1 \"{probe}\" \"{commit}\" {} {} {}\n",
            self.probes, self.request, self.delay
        )
    }

    pub fn request(&self) -> u64 {
        self.request
    }
}

/// How a helper instrument reports on a replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MachineApplyReport {
    Applied,
    /// The engine compiled neither the probe nor the replacement.
    Rejected,
    /// This many instruments failed to start. Each left one Csound error.
    Failed(usize),
}

impl MachineApplyReport {
    /// Read the report for `request` from engine output.
    pub fn find(output: &str, request: u64) -> Option<Self> {
        let prefix = format!("BLUE APPLY {request} ");
        output.split_inclusive('\n').find_map(|line| {
            let report = line.strip_suffix('\n')?.trim_end();
            let report = &report[report.find(&prefix)? + prefix.len()..];
            if report == "REJECTED" {
                return Some(Self::Rejected);
            }
            let (kind, value) = report.split_once(' ')?;
            let value: i64 = value.parse().ok()?;
            match kind {
                "RESULT" if value == 0 => Some(Self::Applied),
                "RESULT" => Some(Self::Rejected),
                "INIT" => Some(Self::Failed(value.try_into().ok()?)),
                _ => None,
            }
        })
    }
}

impl EnginePlan {
    /// Orchestra an engine pass needs to take replacements.
    pub fn engine_helper(&self) -> Option<&'static str> {
        (!self.machine_code.machines.is_empty()).then_some(HELPER)
    }

    /// Whether this pass sounds instruments of the Machine at `target`.
    pub fn has_machine(&self, target: &str) -> bool {
        self.machine_code.machines.contains_key(target)
    }

    /// Whether the committed Machine differs from what the pass was given.
    pub fn machine_pending(&self, document: &ProjectDocument, target: &str) -> Option<bool> {
        let given = self.machine_code.machines.get(target)?;
        let now = document.machine_source(target)?;
        Some(given.source != Source::of(now.0, now.1))
    }

    /// Identifies the committed code of the Machine at `target`.
    pub fn machine_mark(&self, document: &ProjectDocument, target: &str) -> Option<u64> {
        let (template, output) = document.machine_source(target)?;
        let mut hasher = DefaultHasher::new();
        Source::of(template, output).hash(&mut hasher);
        Some(hasher.finish())
    }

    /// The Machines of this pass whose committed code it has not been given.
    pub fn pending_machines(&self, document: &ProjectDocument) -> Vec<String> {
        let mut pending: Vec<_> = self
            .machine_code
            .machines
            .keys()
            .filter(|target| self.machine_pending(document, target) == Some(true))
            .cloned()
            .collect();
        pending.sort();
        pending
    }

    /// Build the replacement of one Machine from `candidate`, a plan compiled
    /// from the committed document the same way as this one. `None` when the
    /// pass already has that code. The error says why only a new Play can.
    pub fn machine_replacement(
        &self,
        candidate: &Self,
        target: &str,
        request: u64,
    ) -> Result<Option<MachineReplacement>, String> {
        let given = self
            .machine_code
            .machines
            .get(target)
            .ok_or("The pass does not contain this Machine.")?;
        let next = candidate
            .machine_code
            .machines
            .get(target)
            .ok_or("The Machine no longer sounds in this range.")?;
        let refuse = |reason: &str| Err(reason.to_owned());
        if candidate.document != self.document {
            return refuse("Another project was opened.");
        }
        if given.source.controls != next.source.controls {
            return refuse("A control was added, removed or renamed.");
        }
        if given.source.shared != next.source.shared {
            return refuse("The Machine's always-on or global code changed.");
        }
        if given.source.output != next.source.output {
            return refuse("The Machine's output mode changed.");
        }
        let (old, new) = (&self.machine_code.startup, &candidate.machine_code.startup);
        if old.code != new.code {
            return refuse("Project global code or tables changed.");
        }
        if old.opcodes != new.opcodes {
            return refuse("Project UDOs changed.");
        }
        if old.audio != new.audio {
            return refuse("Project audio settings changed.");
        }
        if old.mixer != new.mixer {
            return refuse("Mixer channels changed.");
        }
        if given
            .voices
            .iter()
            .map(|v| &v.id)
            .ne(next.voices.iter().map(|v| &v.id))
        {
            return refuse("Score changes renumbered the Machine's instruments.");
        }
        if given.channels != next.channels {
            return refuse("The control layout changed.");
        }

        // Definitions come before their callers, so one pass resolves names.
        let udos = &candidate.machine_code.udos;
        let mut needed: HashSet<&str> = udos
            .iter()
            .map(Opcode::name)
            .filter(|name| next.voices.iter().any(|v| mentions(&v.compiled, name)))
            .collect();
        for opcode in udos.iter().rev() {
            if needed.contains(opcode.name()) {
                needed.extend(calls(opcode, udos));
            }
        }
        let mut names = BTreeMap::new();
        let mut held = given.held.clone();
        let mut fresh = Vec::new();
        for opcode in udos.iter().filter(|o| needed.contains(o.name())) {
            let resolved: Vec<(String, String)> = calls(opcode, udos)
                .map(|call| {
                    let name = names.get(call).cloned().unwrap_or_else(|| call.to_owned());
                    (call.to_owned(), name)
                })
                .collect();
            let name = match held
                .iter()
                .find(|h| h.opcode == *opcode && h.calls == resolved)
            {
                Some(held) => held.name.clone(),
                None => {
                    let name = format!("{}_bla{request}", opcode.name());
                    fresh.push(opcode.renamed(&name, &resolved));
                    held.push(Held {
                        opcode: opcode.clone(),
                        calls: resolved,
                        name: name.clone(),
                    });
                    name
                }
            };
            names.insert(opcode.name().to_owned(), name);
        }
        let renames: Vec<_> = names
            .iter()
            .filter(|(from, to)| from != to)
            .map(|(from, to)| (from.clone(), to.clone()))
            .collect();
        let voices: Vec<_> = next
            .voices
            .iter()
            .map(|voice| {
                let mut sent = voice.compiled.clone();
                apply_private_renames(&mut sent, &renames);
                Voice {
                    sent,
                    ..voice.clone()
                }
            })
            .collect();
        if fresh.is_empty()
            && voices
                .iter()
                .zip(&given.voices)
                .all(|(new, old)| new.sent == old.sent)
        {
            return Ok(None);
        }

        let ids: Vec<_> = next.voices.iter().map(|v| v.id.as_str()).collect();
        let score = self.playback.csd_text.split_once("<CsScore>");
        if let Some(reason) = holds_notes(score.map_or("", |(_, score)| score), &ids) {
            return Err(reason);
        }
        for voice in given.voices.iter().chain(&next.voices) {
            if words(&voice.compiled).any(|word| word == "ihold") {
                return refuse("The instrument holds its notes, which a replacement loses.");
            }
        }
        // Every UDO the new instruments run, whether or not it is new.
        for opcode in udos.iter().filter(|o| needed.contains(o.name())) {
            if let Some(reason) = unsendable(opcode.code(), &candidate.playback.csd_text) {
                return Err(reason);
            }
            if words(opcode.code()).any(|word| word == "ihold") {
                return refuse("The instrument holds its notes, which a replacement loses.");
            }
            if !opcode.plain_header() {
                return refuse("A UDO of the instrument can't be sent.");
            }
        }
        // A loop repeat compiles from the top, where a global has to be
        // defined before the code that reads it.
        let typed: HashSet<String> = [self, candidate]
            .iter()
            .flat_map(|plan| typed_globals(&plan.playback.csd_text))
            .collect();
        let defined = globals([top_level(&self.playback.csd_text).as_str()], &typed);
        let mut old_udos = HashSet::new();
        for udo in given.held.iter().rev() {
            let called = |voice: &Voice| mentions(&voice.sent, &udo.name);
            if old_udos.contains(udo.name.as_str()) || given.voices.iter().any(called) {
                old_udos.insert(udo.name.as_str());
                old_udos.extend(udo.calls.iter().map(|(_, name)| name.as_str()));
            }
        }
        let old_code = (given.voices.iter().map(|v| v.sent.as_str())).chain(
            (given.held.iter())
                .filter(|h| old_udos.contains(h.name.as_str()))
                .map(|h| h.opcode.code()),
        );
        let new_code = (voices.iter().map(|v| v.sent.as_str())).chain(
            udos.iter()
                .filter(|o| needed.contains(o.name()))
                .map(Opcode::code),
        );
        // A UDO may be spelled like a global, under its authored or sent name.
        let called: BTreeSet<String> = (udos.iter().map(Opcode::name))
            .chain(held.iter().flat_map(|h| [h.name.as_str(), h.opcode.name()]))
            .map(str::to_owned)
            .collect();
        let own = |names: BTreeSet<String>| &(&names - &defined) - &called;
        if own(globals(old_code, &typed)) != own(globals(new_code, &typed)) {
            return refuse("The instrument uses other global variables.");
        }
        let udos: String = fresh.iter().map(|o| o.render() + "\n\n").collect();
        let mut probe = udos.clone();
        let mut starts = String::new();
        let mut commit = String::new();
        for (index, voice) in voices.iter().enumerate() {
            let body = body(&voice.sent)?;
            if let Some(reason) = unsendable(body, &candidate.playback.csd_text) {
                return Err(reason);
            }
            let end = format!("blueApplyProbeEnd{request}_{index}");
            if body.contains(&end) {
                return refuse("The instrument can't be replaced.");
            }
            let name = format!("BlueApplyProbe{request}_{index}");
            // Settings of the instance come first. `turnoff` then ends it
            // before it performs a block.
            let settings: usize = body
                .split_inclusive('\n')
                .take_while(|line| {
                    let line = line.trim_start();
                    line.is_empty() || line.starts_with("setksmps") || line.starts_with("xtratim")
                })
                .map(str::len)
                .sum();
            let (settings, rest) = body.split_at(settings);
            // `turnoff` still performs an instance with release time, so
            // jump over all of it. Initialization runs through to the count.
            write!(
                probe,
                "instr {name}\n{settings}turnoff\nkgoto {end}\n{rest}{end}:\n\
                 gkBlueApplyReady init i(gkBlueApplyReady) + 1\nendin\n\n"
            )
            .unwrap();
            // Try it with the fields of a note the pass plays with it.
            let fields = self.first_note(&voice.id).unwrap_or("1");
            writeln!(starts, "i \"{name}\" 0 {fields}").unwrap();
            commit.push_str(&voice.sent);
        }
        write!(probe, "scoreline_i {{{{\n{starts}}}}}\n").unwrap();
        Ok(Some(MachineReplacement {
            target: target.to_owned(),
            request,
            probes: voices.len(),
            delay: candidate.machine_code.startup.two_blocks(),
            probe,
            commit,
            udos,
            replaces: given.state(),
            machine: Machine {
                source: next.source.clone(),
                voices,
                channels: next.channels.clone(),
                held,
            },
        }))
    }

    /// Whether `replacement` was built against the code this pass now has.
    pub fn takes(&self, replacement: &MachineReplacement) -> bool {
        self.machine_code
            .machines
            .get(&replacement.target)
            .is_some_and(|machine| machine.state() == replacement.replaces)
    }

    /// This pass with the Machine code of `earlier`, a plan it came from.
    pub fn with_code_of(&self, earlier: &Self) -> Self {
        let mut plan = self.clone();
        plan.playback.csd_text = earlier.playback.csd_text.clone();
        plan.machine_code = earlier.machine_code.clone();
        plan.machine_mixer_source =
            if std::sync::Arc::ptr_eq(&self.binding_generation, &earlier.binding_generation) {
                earlier.machine_mixer_source
            } else {
                None
            };
        plan
    }

    /// The pass as it is once the engine has taken `replacement`.
    pub fn with_machine(&self, replacement: &MachineReplacement) -> Self {
        let mut plan = self.clone();
        let mut csd = std::mem::take(&mut plan.playback.csd_text);
        self.patch_machine_csd(replacement, &mut csd);
        plan.playback.csd_text = csd;
        // Carry forward the exact source from before the first application.
        // A subsequent replacement cannot bless intervening text changes.
        plan.machine_mixer_source = self.playback.mixer_source_version().and_then(|before| {
            let admitted = match self.machine_mixer_source {
                Some((original, current)) if current == before => original,
                Some(_) => return None,
                None => before,
            };
            self.takes(replacement)
                .then_some((admitted, plan.playback.mixer_source_version()?))
        });
        let code = std::sync::Arc::make_mut(&mut plan.machine_code);
        code.machines
            .insert(replacement.target.clone(), replacement.machine.clone());
        plan
    }

    /// Put `replacement` into an orchestra of this pass, for one that starts
    /// later. This plan is the one the replacement was built against.
    pub fn patch_machine_csd(&self, replacement: &MachineReplacement, csd: &mut String) {
        let Some(given) = self.machine_code.machines.get(&replacement.target) else {
            return;
        };
        for (index, (old, new)) in given
            .voices
            .iter()
            .zip(&replacement.machine.voices)
            .enumerate()
        {
            let text = if index == 0 {
                format!("{}{}", replacement.udos, new.sent)
            } else {
                new.sent.clone()
            };
            // A shared-clock pass wraps blocks, and no Machine sounds there.
            *csd = csd.replacen(&old.sent, &text, 1);
        }
    }

    /// The fields after the start time of the first note of instrument `id`.
    fn first_note(&self, id: &str) -> Option<&str> {
        let score = self.playback.csd_text.split_once("<CsScore>")?.1;
        score.lines().find_map(|line| {
            let line = line.trim_start().strip_prefix('i')?.trim_start();
            let rest = line.strip_prefix(id)?;
            let rest = rest.strip_prefix([' ', '\t'])?.trim_start();
            let (_start, fields) = rest.split_once([' ', '\t'])?;
            Some(fields.trim())
        })
    }
}

/// The statements of a generated instrument block.
fn body(block: &str) -> Result<&str, String> {
    block
        .split_once('\n')
        .and_then(|(_, rest)| rest.rsplit_once("\tendin"))
        .map(|(body, _)| body)
        .ok_or_else(|| "The instrument can't be replaced.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_read_once_its_line_is_whole() {
        let find = |text| MachineApplyReport::find(text, 3);
        assert_eq!(find("BLUE APPLY 3 RESULT 0"), None);
        assert_eq!(find("BLUE APPLY 2 RESULT 0\n"), None);
        assert_eq!(
            find("BLUE APPLY 3 RESULT 0\n"),
            Some(MachineApplyReport::Applied)
        );
        assert_eq!(
            find("BLUE APPLY 3 RESULT -1\n"),
            Some(MachineApplyReport::Rejected)
        );
        assert_eq!(
            find("x\nBLUE APPLY 3 REJECTED\r\n"),
            Some(MachineApplyReport::Rejected)
        );
        assert_eq!(
            find("BLUE APPLY 3 INIT 2\n"),
            Some(MachineApplyReport::Failed(2))
        );
    }
}
