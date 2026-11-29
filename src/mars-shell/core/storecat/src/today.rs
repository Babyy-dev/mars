use std::time::SystemTime;

use crate::app::AppIndex;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Today<'a> {
    pub day: Option<AppIndex>,
    pub week: Vec<AppIndex>,
    pub lists: Vec<TodayList<'a>>,
    pub recent: Vec<Recent<'a>>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TodayList<'a> {
    pub title: &'a str,
    pub apps: Vec<AppIndex>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Recent<'a> {
    pub app: AppIndex,
    pub version: &'a str,
    pub date: SystemTime,
}
