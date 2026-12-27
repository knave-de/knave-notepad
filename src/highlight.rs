//! Colors source code with Tree-sitter on a background thread.
//!
//! Text is always drawn at once and gains its colors when they are ready. Grammars are
//! official WebAssembly builds, which run sandboxed. They are not shipped with Notes: each
//! is downloaded when its language is first needed and checked against a pinned checksum.
mod grammars;
#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator, WasmStore};

/// Longer code stays plain, so editing it does not keep a processor busy.
pub const LIMIT: usize = 1024 * 1024;
/// How long to wait before trying a failed download again.
const RETRY: Duration = Duration::from_secs(60);

struct Asset {
    url: &'static str,
    hash: &'static str,
}

pub struct Grammar {
    pub name: &'static str,
    pub title: &'static str,
    /// Other names for the language after a code fence.
    aliases: &'static [&'static str],
    wasm: Asset,
    /// Color queries, from general to specific.
    queries: &'static [Asset],
    /// Corrections to those queries.
    extra: &'static str,
}

impl std::fmt::Debug for Grammar {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// Find a grammar by its name or by what people write after a code fence.
pub fn grammar(name: &str) -> Option<&'static Grammar> {
    let name = name.to_lowercase();
    grammars::GRAMMARS
        .iter()
        .find(|grammar| grammar.name == name || grammar.aliases.contains(&name.as_str()))
}

/// What a piece of code is. The palette gives each role a color from the Knave theme.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Keyword,
    Function,
    Type,
    String,
    Constant,
    Comment,
    Removed,
}

/// In data formats the keys carry the structure. In code, properties are everywhere.
fn is_key(capture: &str, grammar: &str) -> bool {
    capture == "string.special.key"
        || (capture == "property" && matches!(grammar, "yaml" | "toml" | "css"))
}

/// The role for a Tree-sitter capture. `None` is drawn as ordinary text.
fn role(capture: &str, grammar: &str) -> Option<Role> {
    if is_key(capture, grammar) {
        return Some(Role::Function);
    }
    Some(match capture.split('.').next()? {
        "keyword" | "conditional" | "repeat" | "include" | "exception" | "import" | "preproc"
        | "tag" => Role::Keyword,
        "function" | "method" => Role::Function,
        "type" | "constructor" | "module" | "namespace" | "attribute" => Role::Type,
        "string" | "character" => Role::String,
        "constant" | "number" | "boolean" | "escape" => Role::Constant,
        "comment" => Role::Comment,
        "diff" if capture == "diff.plus" => Role::String,
        "diff" if capture == "diff.minus" => Role::Removed,
        _ => return None,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub role: Role,
}

/// The spans that touch a range. Spans are in order and do not overlap.
pub fn within<'a>(spans: &'a [Span], range: &Range<usize>) -> &'a [Span] {
    let first = spans.partition_point(|span| span.range.end <= range.start);
    let last = spans.partition_point(|span| span.range.start < range.end);
    &spans[first..last.max(first)]
}

/// Code to color, and where it is in the document. Quoted code has a gap at each line.
#[derive(Clone, Debug)]
pub struct Block {
    pub grammar: &'static Grammar,
    pub ranges: Vec<Range<usize>>,
}

/// The colors of one document.
#[derive(Default)]
pub struct Colors {
    text: String,
    version: u64,
    requested: bool,
    pub spans: Vec<Span>,
}

impl Colors {
    /// Move colors along with an edit, so they stay in place until new ones arrive.
    pub fn follow(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        let old = self.text.as_bytes();
        let new = text.as_bytes();
        let mut head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        while !text.is_char_boundary(head) || !self.text.is_char_boundary(head) {
            head -= 1;
        }
        let rest = old[head..].iter().rev().zip(new[head..].iter().rev());
        let mut tail = rest.take_while(|(a, b)| a == b).count();
        while !text.is_char_boundary(new.len() - tail)
            || !self.text.is_char_boundary(old.len() - tail)
        {
            tail -= 1;
        }
        let (old_end, new_end) = (old.len() - tail, new.len() - tail);
        // Text inserted between two spans joins neither.
        for Span { range, .. } in &mut self.spans {
            if range.start >= old_end {
                range.start = range.start - old_end + new_end;
            } else if range.start > head {
                range.start = new_end;
            }
            if range.end > head {
                range.end = match range.end.checked_sub(old_end) {
                    Some(after) => new_end + after,
                    None => head,
                };
            }
        }
        self.spans.retain(|span| span.range.start < span.range.end);
        self.text = text.to_owned();
        self.requested = false;
    }

    /// Ask for colors again, for example after a file changes type.
    pub fn refresh(&mut self) {
        self.requested = false;
    }

    /// Send the followed text to the worker, once.
    pub fn request(&mut self, id: &str, blocks: impl FnOnce() -> Vec<Block>, worker: &Highlighter) {
        if std::mem::replace(&mut self.requested, true) {
            return;
        }
        self.version += 1;
        let blocks = blocks();
        let length: usize = blocks
            .iter()
            .flat_map(|block| block.ranges.iter().map(Range::len))
            .sum();
        if length == 0 || length > LIMIT {
            self.spans.clear();
            return;
        }
        worker.send(Message::Color(Job {
            id: id.to_owned(),
            version: self.version,
            text: self.text.clone(),
            blocks,
        }));
    }

    /// Use finished colors unless the text has changed since. True when they are used.
    pub fn receive(&mut self, version: u64, spans: Vec<Span>) -> bool {
        let current = self.requested && self.version == version && self.spans != spans;
        if current {
            self.spans = spans;
        }
        current
    }
}

struct Job {
    id: String,
    version: u64,
    text: String,
    blocks: Vec<Block>,
}

enum Message {
    Color(Job),
    Download(bool),
    Fetched(&'static Grammar, Result<(), String>),
}

#[derive(Debug)]
pub enum Reply {
    Colored {
        id: String,
        version: u64,
        spans: Vec<Span>,
    },
    Downloading(&'static str),
    Downloaded(&'static str),
    Failed(&'static str, String),
}

type Fetch = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

pub struct Highlighter {
    messages: Sender<Message>,
    pub replies: Receiver<Reply>,
}

impl Highlighter {
    /// Start the worker. `wake` runs on it whenever a reply is ready.
    pub fn new(dir: PathBuf, download: bool, wake: impl Fn() + Send + 'static) -> Self {
        Self::with_fetch(dir, download, Arc::new(fetch), wake)
    }

    fn with_fetch(
        dir: PathBuf,
        download: bool,
        fetch: Fetch,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (messages, receive) = channel();
        let (reply, replies) = channel();
        let worker = Worker {
            engine: Engine::new(dir),
            download,
            fetch,
            messages: messages.clone(),
            reply: Box::new(move |message| {
                let _ = reply.send(message);
                wake();
            }),
            fetching: HashSet::new(),
            failed: HashMap::new(),
            waiting: Vec::new(),
            colored: HashMap::new(),
        };
        std::thread::spawn(move || worker.run(&receive));
        Self { messages, replies }
    }

    fn send(&self, message: Message) {
        // The worker only stops if it panics; text then simply stays plain.
        let _ = self.messages.send(message);
    }
    pub fn set_download(&self, download: bool) {
        self.send(Message::Download(download));
    }
}

type Key = (&'static str, blake3::Hash);

struct Worker {
    engine: Engine,
    download: bool,
    fetch: Fetch,
    messages: Sender<Message>,
    reply: Box<dyn Fn(Reply) + Send>,
    fetching: HashSet<&'static str>,
    failed: HashMap<&'static str, Instant>,
    /// Documents with code whose grammar is not installed.
    waiting: Vec<Job>,
    /// Blocks of the last document, so an edit recolors only the block it is in.
    colored: HashMap<Key, Arc<Vec<Span>>>,
}

/// Queue a job in place of an older one for the same document.
fn queue(jobs: &mut Vec<Job>, job: Job) {
    jobs.retain(|other| other.id != job.id);
    jobs.push(job);
}

impl Worker {
    fn run(mut self, receive: &Receiver<Message>) {
        while let Ok(message) = receive.recv() {
            let mut jobs = Vec::new();
            for message in std::iter::once(message).chain(receive.try_iter()) {
                match message {
                    Message::Color(job) => {
                        self.waiting.retain(|other| other.id != job.id);
                        queue(&mut jobs, job);
                    }
                    Message::Download(download) => {
                        self.download = download;
                        self.failed.clear();
                        self.resume(&mut jobs);
                    }
                    Message::Fetched(grammar, result) => {
                        self.fetching.remove(grammar.name);
                        match result {
                            Ok(()) => (self.reply)(Reply::Downloaded(grammar.title)),
                            Err(error) => {
                                self.failed.insert(grammar.name, Instant::now());
                                (self.reply)(Reply::Failed(grammar.title, error));
                            }
                        }
                        self.resume(&mut jobs);
                    }
                }
            }
            for job in jobs {
                self.color(job);
            }
        }
    }

    fn resume(&mut self, jobs: &mut Vec<Job>) {
        for job in self.waiting.drain(..) {
            if jobs.iter().all(|other| other.id != job.id) {
                jobs.push(job);
            }
        }
    }

    fn color(&mut self, job: Job) {
        let mut spans = Vec::new();
        let mut colored = HashMap::new();
        let mut missing = false;
        for block in &job.blocks {
            let source: String = block
                .ranges
                .iter()
                .map(|range| &job.text[range.clone()])
                .collect();
            let key = (block.grammar.name, blake3::hash(source.as_bytes()));
            let found = match self.colored.get(&key).or_else(|| colored.get(&key)) {
                Some(found) => found.clone(),
                None => match self.engine.color(block.grammar, &source) {
                    Ok(Some(found)) => Arc::new(found),
                    Ok(None) => {
                        missing = true;
                        self.fetch(block.grammar);
                        continue;
                    }
                    Err(error) => {
                        (self.reply)(Reply::Failed(block.grammar.title, error));
                        continue;
                    }
                },
            };
            place(&found, &block.ranges, &mut spans);
            colored.insert(key, found);
        }
        self.colored = colored;
        (self.reply)(Reply::Colored {
            id: job.id.clone(),
            version: job.version,
            spans,
        });
        if missing {
            queue(&mut self.waiting, job);
        }
    }

    /// Download a grammar without holding up documents that do not need it.
    fn fetch(&mut self, grammar: &'static Grammar) {
        let failed = self.failed.get(grammar.name);
        if !self.download
            || failed.is_some_and(|at| at.elapsed() < RETRY)
            || !self.fetching.insert(grammar.name)
        {
            return;
        }
        (self.reply)(Reply::Downloading(grammar.title));
        let (dir, fetch) = (self.engine.dir.clone(), self.fetch.clone());
        let messages = self.messages.clone();
        std::thread::spawn(move || {
            let result = install(&dir, grammar, &*fetch);
            let _ = messages.send(Message::Fetched(grammar, result));
        });
    }
}

/// Map spans in joined code back to where its parts are in the document.
fn place(spans: &[Span], ranges: &[Range<usize>], placed: &mut Vec<Span>) {
    let mut start = 0;
    for range in ranges {
        let joined = start..start + range.len();
        placed.extend(within(spans, &joined).iter().map(|span| Span {
            range: range.start + span.range.start.max(joined.start) - joined.start
                ..range.start + span.range.end.min(joined.end) - joined.start,
            role: span.role,
        }));
        start = joined.end;
    }
}

struct Loaded {
    language: Language,
    query: Query,
    captures: Vec<Option<Capture>>,
}

#[derive(Clone, Copy)]
struct Capture {
    role: Option<Role>,
    /// Queries disagree on whether the first or last match for a node counts, so more
    /// specific captures win. The last wins among equals.
    rank: u8,
}

/// `None` for captures that are not about color, such as spell checking hints.
fn capture(name: &str, grammar: &str) -> Option<Capture> {
    let rank = match name {
        "spell" | "nospell" | "clean" => return None,
        name if name.starts_with('_') => return None,
        // The marker belongs to its line.
        "punctuation.special" if grammar == "diff" => return None,
        name if is_key(name, grammar) => 3,
        "variable" | "property" => 0,
        // Often a guess from an initial capital.
        "constructor" => 1,
        _ => 2,
    };
    Some(Capture {
        role: role(name, grammar),
        rank,
    })
}

struct Engine {
    dir: PathBuf,
    /// Created for the first grammar, because it takes memory.
    parser: Option<Parser>,
    loaded: HashMap<&'static str, Option<Arc<Loaded>>>,
}

impl Engine {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            parser: None,
            loaded: HashMap::new(),
        }
    }

    /// `None` when the grammar is not installed. A broken grammar is reported once.
    fn color(&mut self, grammar: &Grammar, source: &str) -> Result<Option<Vec<Span>>, String> {
        let loaded = match self.loaded.get(grammar.name) {
            Some(Some(loaded)) => loaded.clone(),
            Some(None) => return Ok(Some(Vec::new())),
            None => {
                let Some(wasm) = installed(&self.dir, &grammar.wasm) else {
                    return Ok(None);
                };
                let mut queries = String::new();
                for asset in grammar.queries {
                    let Some(query) = installed(&self.dir, asset) else {
                        return Ok(None);
                    };
                    queries.push_str(&String::from_utf8_lossy(&query));
                    queries.push('\n');
                }
                queries.push_str(grammar.extra);
                let loaded = self.load(grammar.name, &wasm, &queries).map(Arc::new);
                let entry = loaded.as_ref().ok().cloned();
                self.loaded.insert(grammar.name, entry);
                loaded?
            }
        };
        let parser = self.parser.as_mut().ok_or("no parser")?;
        parser
            .set_language(&loaded.language)
            .map_err(|error| error.to_string())?;
        let tree = parser.parse(source, None).ok_or("could not parse")?;
        Ok(Some(color(&loaded, &tree, source)))
    }

    fn load(&mut self, name: &'static str, wasm: &[u8], queries: &str) -> Result<Loaded, String> {
        let mut parser = match self.parser.take() {
            Some(parser) => parser,
            None => {
                let store = WasmStore::new(&wasmtime::Engine::default());
                let mut parser = Parser::new();
                parser
                    .set_wasm_store(store.map_err(|error| error.to_string())?)
                    .map_err(|error| error.to_string())?;
                parser
            }
        };
        let mut store = parser.take_wasm_store().ok_or("no WebAssembly store")?;
        let language = store.load_language(name, wasm);
        let kept = parser.set_wasm_store(store);
        self.parser = Some(parser);
        kept.map_err(|error| error.to_string())?;
        let language = language.map_err(|error| error.to_string())?;
        let mut query = Query::new(&language, queries).map_err(|error| error.to_string())?;
        // A condition only another editor understands would otherwise always hold.
        for pattern in 0..query.pattern_count() {
            let known = |operator: &str| operator.starts_with("set");
            if !query
                .general_predicates(pattern)
                .iter()
                .all(|predicate| known(&predicate.operator))
            {
                query.disable_pattern(pattern);
            }
        }
        let names = query.capture_names().iter();
        let captures = names.map(|found| capture(found, name)).collect();
        Ok(Loaded {
            language,
            query,
            captures,
        })
    }
}

fn color(loaded: &Loaded, tree: &tree_sitter::Tree, source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut open: Vec<(usize, Option<Role>)> = Vec::new();
    let mut position = 0;
    // Inner nodes are drawn over outer ones.
    let mut advance = |open: &mut Vec<(usize, Option<Role>)>, to: usize| {
        while position < to {
            while open.last().is_some_and(|(end, _)| *end <= position) {
                open.pop();
            }
            let (end, role) = open.last().copied().unwrap_or((to, None));
            let end = end.min(to);
            if let Some(role) = role {
                match spans.last_mut() {
                    Some(Span { range, role: last }) if range.end == position && *last == role => {
                        range.end = end;
                    }
                    _ => spans.push(Span {
                        range: position..end,
                        role,
                    }),
                }
            }
            position = end;
        }
    };
    let mut cursor = QueryCursor::new();
    let mut captures = cursor.captures(&loaded.query, tree.root_node(), source.as_bytes());
    let mut last = None;
    while let Some((found, index)) = captures.next() {
        let node = found.captures()[*index];
        let range = node.node.byte_range();
        let Some(Capture { role, rank }) = loaded.captures[node.index as usize] else {
            continue;
        };
        if range.is_empty() {
            continue;
        }
        if let Some((id, best)) = &mut last
            && *id == node.node.id()
        {
            if rank >= *best
                && let Some((_, drawn)) = open.last_mut()
            {
                *drawn = role;
                *best = rank;
            }
            continue;
        }
        last = Some((node.node.id(), rank));
        advance(&mut open, range.start);
        open.push((range.end, role));
    }
    advance(&mut open, source.len());
    spans
}

fn matches(asset: &Asset, bytes: &[u8]) -> bool {
    blake3::hash(bytes).to_hex().as_str() == asset.hash
}

/// Read a downloaded file. A damaged one counts as missing, so it is downloaded again.
fn installed(dir: &Path, asset: &Asset) -> Option<Vec<u8>> {
    let bytes = fs::read(dir.join(asset.hash)).ok()?;
    matches(asset, &bytes).then_some(bytes)
}

fn install(
    dir: &Path,
    grammar: &Grammar,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    for asset in std::iter::once(&grammar.wasm).chain(grammar.queries) {
        if installed(dir, asset).is_some() {
            continue;
        }
        let bytes = fetch(asset.url)?;
        if !matches(asset, &bytes) {
            return Err("the download does not match its checksum".into());
        }
        // Two grammars can share a query, so each download has its own temporary name.
        let part = dir.join(format!("{}.{}.part", asset.hash, grammar.name));
        fs::write(&part, &bytes)
            .and_then(|()| fs::rename(&part, dir.join(asset.hash)))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .https_only(true)
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut response| {
            response
                .body_mut()
                .with_config()
                .limit(32 * 1024 * 1024)
                .read_to_vec()
        })
        .map_err(|error| error.to_string())
}
