use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct User {
    pub id: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Daily {
    pub puzzle_id: String,
    pub attempt: Option<Attempt>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub puzzle_id: String,
    pub date: String,
    pub status: AttemptStatus,
    pub score: i64,
    pub depth: i64,
    pub round: Option<CurrentRound>,
    pub results: Vec<RoundResult>,
    pub server_now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AttemptStatus {
    Ready,
    Active,
    Completed,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CurrentRound {
    pub index: i64,
    pub text: String,
    pub deadline: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct RoundResult {
    pub index: i64,
    pub text: String,
    pub answer: Option<String>,
    pub canonical: Option<String>,
    pub tier: Option<String>,
    pub points: i64,
    pub outcome: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub rank: i64,
    pub name: String,
    pub score: i64,
    pub depth: i64,
    pub is_me: bool,
}
