use crate::agent::Trouble;
use crate::policy::capability::{ToolQuestion, ToolSetup};
use crate::policy::gate::Kind;
use crate::policy::internet::{Question, SearchState};
use crate::policy::simulation::{SimulatedSend, Simulation};
use crate::protocol::{MessagePart, ProtocolVersion};
use crate::work::state::WorkState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A chat as the person sees it, oldest message first.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub channel_id: String,
    /// Moves when anything shown here moves.
    pub revision: String,
    /// What a new request has to name. A restore changes it. Missing from a
    /// program that cannot restore.
    #[serde(default = "first_authority")]
    pub authority_generation: String,
    pub brain: BrainView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewView>,
    /// Missing from a program that cannot search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<SearchView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedules: Vec<ScheduleView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<WayView>,
    /// What Sandy remembers. Missing from a program that cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Vec<MemoryView>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recalls: Vec<RecallView>,
    /// How many skills Sandy has. Only who sits at the computer is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simulated_sends: Vec<SimulatedSend>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_held: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_setups: Vec<ToolSetup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectView>,
    pub turns: Vec<Turn>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    pub schedule_id: String,
    pub message_id: String,
    pub text: String,
    pub at: String,
    pub days: String,
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<String>,
}
/// How the person wants a kind of work done: kept, or only proposed under the
/// answer of `message_id`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WayView {
    pub way_id: String,
    pub message_id: String,
    pub name: String,
    pub when: String,
    pub how: String,
    pub kept: bool,
    /// Names what is shown here. To keep it, the person says which one they saw.
    pub revision: String,
    /// The rules of a kept one of the same name, which go when this one is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
}

/// The assistant that something Sandy remembers came from.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemorySource {
    Chatgpt,
    Claude,
    Gemini,
    Other,
    /// What the program of the same maker on this computer kept.
    ChatgptApp,
    ClaudeApp,
    GeminiApp,
    /// Sandy noted it from a request.
    Chat,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecallState {
    Working,
    /// It kept nothing here.
    Nothing,
    SignedOut,
    Limit,
    Failed,
}

/// A program that is telling what it kept of the person, or could not.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecallView {
    pub source: MemorySource,
    pub state: RecallState,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryView {
    pub source: MemorySource,
    /// Names a note of Sandy, and the request it is from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    pub text: String,
    /// When the person last changed it, in milliseconds.
    pub at: i64,
}

/// A skill of an AI program on this computer, or one that Sandy has.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillView {
    pub name: String,
    pub about: String,
    pub kept: bool,
    /// It cannot be brought.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub too_big: bool,
}

/// A plugin of an AI program on this computer, or one that Sandy has.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub name: String,
    pub about: String,
    /// How many Sandy can take from it. Without any it cannot be brought.
    pub skills: u32,
    /// The services it connects to, which come along.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    /// It also has a connection that stays behind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connects: bool,
    pub kept: bool,
    /// It cannot be brought.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub too_big: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ClockView {
    pub planned: String,
    /// The request whose schedule sent this message, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late: Option<String>,
}

fn first_authority() -> String {
    "1".into()
}

/// Whether Sandy may search, and the companies that get the words.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct SearchView {
    pub state: SearchState,
    /// In the order they are asked.
    pub readers: Vec<String>,
    /// A message may ask for research.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub research: bool,
}

/// One message and what came of it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub message_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<ClockView>,
    pub parts: Vec<MessagePart>,
    /// Missing while the message waits behind other work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<WorkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<ChatReply>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkView {
    pub work_id: String,
    pub state: WorkState,
    pub revision: String,
    /// When Sandy last took the job up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<crate::ports::UnixMillis>,
    /// What was finished so far, from the journal and in order. An answered job
    /// has none: [`ChatReply::did`] says what was done.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<FinishedStep>,
    /// Missing while the brain thinks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<Doing>,
    /// The words of the answer as far as they have come, while the job is worked
    /// on. They may be taken back. A job the person stopped keeps those they
    /// could read then: they are no answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writing: Option<String>,
    /// Since when that has lasted, while the job is worked on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<crate::ports::UnixMillis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<Trouble>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go_on_at: Option<crate::ports::UnixMillis>,
    /// The earlier job whose result this one waits for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<String>,
    /// The request went out as a guest send.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guest: bool,
    /// What waits for a yes or no, with `needs_permission`. An answered question
    /// is not among them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<QuestionView>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    pub question_id: String,
    #[serde(flatten)]
    pub question: Action,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Action {
    Internet(Question),
    Simulation(Simulation),
    Setup(Box<ToolQuestion>),
}

/// A service that came with a plugin and where the person may have an account.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ServiceView {
    pub name: String,
    pub site: String,
    pub address: String,
    pub state: ServiceState,
    /// Why the last sign-in came to nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<ServiceProblem>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceState {
    Off,
    /// The person is signing in, in the browser of the computer.
    SigningIn,
    On,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceProblem {
    /// It only lets in programs that its maker has admitted.
    NotAdmitted,
    Declined,
    Failed,
    Offline,
    TimedOut,
}

/// What Sandy is doing now. The app writes the sentence.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Doing {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// How many files the call is about, when more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// The words that are searched for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// The site whose page is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// `words` are a question that is looked into, and not those of a search.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub research: bool,
    /// The AI that looks into it with a research of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The service where the person has an account that it is done at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    /// The kind of work that the AI in `by` does on a project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
}

/// Neighbours of one kind that went the same way are one step, so that one that
/// failed never hides in one that worked.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FinishedStep {
    #[serde(flatten)]
    pub what: Doing,
    /// How long it took, with the thinking before it.
    pub millis: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    /// The brain's words.
    pub text: String,
    /// Applies to these words only. Files and actions are never reviewed here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewOutcome>,
    pub files: Vec<HandedFile>,
    /// What was done, from the journal and not from the brain.
    pub did: Vec<Did>,
    /// The skills it was made with, from the journal too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Made files that could not be handed over. The app writes the sentence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// The files are handed over, and the brain's closing words never came.
    /// The app writes the sentence.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub words_missing: bool,
    /// What went over the internet, from the journal. Missing when nothing did,
    /// nothing was asked and the answer names no earlier source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<WebView>,
}

/// What an answer took from the internet. [`Did`] has no entry for it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct WebView {
    pub searches: Vec<Searched>,
    /// Every page that was opened, and every search result whose address stands
    /// in the answer, also one of an earlier request of the chat.
    pub sources: Vec<Source>,
    /// The sites the person said no to.
    pub declined: Vec<String>,
    /// The person said no to searching at all.
    #[serde(
        default,
        rename = "searchDeclined",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub search_declined: bool,
    /// The search words the person said no to, where only those were asked about.
    #[serde(
        default,
        rename = "declinedWords",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub declined_words: Vec<String>,
    /// The sites that were asked for a page and gave none. Something was sent to
    /// them all the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
    /// Every other site that something was sent to, on the way to a page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<String>,
    /// The services where the person has an account that were used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Searched {
    pub words: String,
    /// The companies that were sent the words. None when all of them had just
    /// failed, so that nothing was sent.
    pub with: Vec<String>,
    /// None of them gave results.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Source {
    pub address: String,
    pub site: String,
    pub title: String,
    /// The page itself was read for this answer. Otherwise it is known from a
    /// search or from an earlier request.
    pub opened: bool,
}

/// A file Sandy made. Every version has its own id.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandedFile {
    pub file_id: String,
    pub name: String,
    /// The folder the file was sorted into, with "/" between levels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub version: u32,
    pub media_type: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
    /// What changed against the file it was made from. Only when the two were
    /// compared and differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Changed>,
}

/// What the program found, not what the brain says. The app writes the sentence.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// The name the person knows the other file by.
    pub against: String,
    /// The other file is one the person gave, not one Sandy made before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub given: bool,
    /// Counts of all lines.
    pub changed: u32,
    pub added: u32,
    pub gone: u32,
    /// The first of them, at most 100.
    pub lines: Vec<ChangedLine>,
}

/// A line that is only gone has no `after`, one that is only new no `before`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangedLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// How often a kind of tool ran, and the files it read or made.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Did {
    pub kind: Kind,
    pub times: u32,
    pub files: Vec<String>,
    /// Of the files it was to read, those it could not open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
    /// AI programs did it on a project. What they did there is not in the journal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub others: bool,
}

/// The state of the connection, with what is true of each way to connect.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct BrainView {
    #[serde(flatten)]
    pub state: BrainState,
    /// None for a program on this computer that stands in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ways: BTreeMap<BrainMaker, WayFacts>,
    /// The offer of the free guest send. Only a local desktop without a signed-in
    /// AI is told it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "guestOffer"
    )]
    pub guest_offer: Option<String>,
    /// The AI programs Sandy knows and whether each is on this computer. None
    /// until somebody asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistants: Option<Vec<AssistantView>>,
    /// Those the person chose. The first is asked first, the next stands in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<Assistant>,
    /// Who does which kind of work. Empty with fewer than two AI programs, as
    /// there is nothing to divide then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<RoleView>,
}

/// A kind of work that Sandy hands to an AI program.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Write,
    Check,
    Test,
    Pictures,
}

impl Role {
    pub const ALL: [Self; 4] = [Self::Write, Self::Check, Self::Test, Self::Pictures];
}

/// Who does it: the first one is asked first, the next stands in.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RoleView {
    pub role: Role,
    pub order: Vec<Assistant>,
}

/// Something bigger that Sandy lets AI programs work on. They work in a copy, so
/// nothing of the person's changes before they accept it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub project_id: String,
    /// The request that worked on it last. None for a folder that was only added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_id: Option<String>,
    pub name: String,
    pub state: ProjectState,
    /// The person's own folder. None for a new project that was never accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// What accepting it would change, of a long list the first ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ProjectFile>,
    pub changed: u32,
    /// Who did what since it was last accepted, in that order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done_by: Vec<DoneBy>,
    /// None when there is nothing to open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<ProjectDoor>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectState {
    /// Nothing waits for the person.
    Idle,
    /// An AI program is at work in the copy.
    Working,
    /// Changes wait to be accepted or cancelled.
    Ready,
    Accepted,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ProjectFile {
    pub path: String,
    pub change: Change,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Added,
    Changed,
    Removed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct DoneBy {
    pub role: Role,
    pub by: Assistant,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectDoor {
    Closed,
    Opening,
    Open,
    /// It could not be started.
    Failed,
}

/// Why the person's folder was left as it was.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectProblem {
    /// The same files were changed there meanwhile.
    Changed,
    /// There is no folder at that place, or Sandy may not write there.
    Folder,
    /// Too much to copy.
    TooBig,
    /// An AI program is still at work on it.
    Busy,
}

/// An AI program the person may have on this computer, signed in to their own
/// account there.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Assistant {
    Chatgpt,
    Claude,
    Gemini,
    Copilot,
    Grok,
    Meta,
    Deepseek,
    Kimi,
    Qwen,
    Cursor,
    Mistral,
    Goose,
    Kiro,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct AssistantView {
    pub assistant: Assistant,
    pub state: AssistantState,
    pub cost: AssistantCost,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssistantState {
    /// Not on this computer.
    Missing,
    /// There, and being asked whether it can be used.
    Checking,
    /// There, and the person has to sign in to it first.
    SignedOut,
    Ready,
    /// There, but it did not say whether it can be used.
    Unclear,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssistantCost {
    /// It is signed in to a subscription.
    Plan,
    /// It is signed in with a key that is paid by use.
    PerUse,
    /// It did not say.
    Unstated,
}

/// What the person may be told of one way before anything is sent. It says what
/// the requests ask for, no more.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WayFacts {
    /// The companies that read what is sent, by the names they go by.
    pub readers: Vec<String>,
    /// Whether they keep it.
    pub kept: Promise,
    /// Whether they learn from it.
    pub learned: Promise,
    /// The most days any of them keeps it, when that is known and not none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_days: Option<u16>,
    /// Whether any of them sees pictures themselves, when a list says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sees_pictures: Option<bool>,
    /// About how many small jobs fit in a day, where the number is limited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jobs_a_day: Option<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Promise {
    /// Every request asks for companies that are listed as not doing it.
    No,
    /// Nothing can be promised.
    Unstated,
}

/// The connection to the brain. It never carries a token.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BrainState {
    Missing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SignInProblem>,
    },
    /// The person is signing in at this address.
    SigningIn { address: String },
    Ready {
        with: BrainMaker,
        /// The free requests of today, when the maker counts them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        free: Option<FreeSteps>,
    },
    /// Still signed in. The last check did not allow sending a request.
    Unavailable {
        with: BrainMaker,
        problem: AvailabilityProblem,
    },
    /// It was connected and has to be signed in again.
    SignedOut {
        with: BrainMaker,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SignInProblem>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AvailabilityProblem {
    /// The maker answered but did not rule out extra charges.
    BillingUnknown,
    /// No answer. A later check can try again.
    Offline,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum BrainMaker {
    Chatgpt,
    /// Free models, through OpenRouter.
    Openrouter,
    /// The AI programs on this computer that the person chose.
    Installed,
    /// A program on this computer that stands in for one.
    Test,
}

/// Requests to free models today, one for each step of a brain.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FreeSteps {
    pub used: u64,
    pub left: u64,
    /// Explicitly confirmed daily total for this count. Older hosts omit it.
    /// It is only valid when `used + left == limit > 0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

/// Why the last sign-in came to nothing, or what is left to say after it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignInProblem {
    /// The person said no, or no to using their plan.
    Declined,
    /// The account may not be used by other apps.
    NotAllowed,
    TimedOut,
    Offline,
    Failed,
    /// Signed out here, but OpenAI has not confirmed it. Sandy tries again.
    SignOutUnconfirmed,
    /// Sandy forgot the key. Only the person can delete it at the maker.
    KeyRemains,
    /// A price was reported, so Sandy ended the connection.
    Charged,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrainControl {
    SignIn,
    Cancel,
    SignOut,
    /// Look which AI programs are on this computer.
    Look,
    /// Use the named AI programs, the first one first. None of them is a choice
    /// too.
    Choose,
    /// Open the sign-in of the one named AI program, for the person to do.
    OpenSignIn,
    /// Open a window that installs the one named AI program and then its sign-in.
    Install,
    /// Divide the work as `roles` says.
    Roles,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ReviewView {
    pub revision: String,
    pub automatic: bool,
    pub brain: BrainState,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ReviewOutcome {
    pub with: BrainMaker,
    pub status: ReviewStatus,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Skipped,
    Unchanged,
    Revised,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewControl {
    SignIn,
    Cancel,
    SignOut,
    Automatic,
    Off,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlReview {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub seen: String,
    pub control: ReviewControl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<BrainMaker>,
}

/// It has no command id: repeating one is harmless. A second `sign_in` gives the
/// address of the one under way.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlBrain {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub control: BrainControl,
    /// Which way to sign in. Named with `sign_in` and with nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<BrainMaker>,
    /// Named with `choose`, each at most once, and with `open_sign_in` and
    /// `install`, one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistants: Option<Vec<Assistant>>,
    /// Named with `roles`, each role at most once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<RoleView>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetChat {
    #[serde(rename = "protocol")]
    _protocol: ProtocolVersion,
    #[serde(rename = "operation")]
    _operation: String,
    pub channel_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReadFile {
    #[serde(rename = "protocol")]
    _protocol: ProtocolVersion,
    #[serde(rename = "operation")]
    _operation: String,
    pub file_id: String,
    #[serde(default, deserialize_with = "crate::protocol::not_null")]
    pub version: Option<String>,
    #[serde(default, deserialize_with = "crate::protocol::not_null")]
    pub page: Option<u64>,
    pub offset: u64,
    pub length: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    #[serde(rename = "protocol")]
    _protocol: ProtocolVersion,
    #[serde(rename = "operation")]
    _operation: String,
    pub channel_id: String,
    pub words: String,
    #[serde(default, deserialize_with = "crate::protocol::not_null")]
    pub before: Option<String>,
}

/// The requests that a search found, newest first.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub hits: Vec<Hit>,
    /// Older ones are there too.
    pub more: bool,
    /// False when no request has every word. These have the most.
    pub all: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub message_id: String,
    pub at: crate::ports::UnixMillis,
    /// Whose words `snippet` shows.
    pub by: By,
    /// The file whose name was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub snippet: String,
    pub given: Vec<GivenFile>,
    pub files: Vec<HandedFile>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum By {
    You,
    Sandy,
    File,
}

/// A file that the person gave, named as in the request that brought it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GivenFile {
    pub item_id: String,
    pub name: String,
    pub version: String,
    pub digest: String,
    pub size: u64,
}
