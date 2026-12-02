use chrono::{Datelike, NaiveDate};
use std::io;
use std::path::Path;

pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) struct Event<'a> {
    pub kind: &'a str,
    fields: &'a str,
}

impl<'a> Event<'a> {
    pub fn from_log(line: &'a str) -> Option<Self> {
        Self::from_body(line.split_once("recruitment_census] ")?.1)
    }

    pub fn from_body(line: &'a str) -> Option<Self> {
        let (kind, fields) = line.trim_end().split_once(' ')?;
        Some(Self { kind, fields })
    }

    pub fn optional(&self, name: &str) -> Option<&'a str> {
        self.fields.split_ascii_whitespace().find_map(|field| {
            let (key, value) = field.split_once('=')?;
            (key == name).then_some(value)
        })
    }

    pub fn get(&self, name: &str) -> Result<&'a str> {
        self.optional(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("missing {name} in {} {}", self.kind, self.fields),
            )
            .into()
        })
    }

    pub fn id(&self, name: &str) -> Result<u32> {
        Ok(self.get(name)?.parse()?)
    }

    pub fn date(&self, name: &str) -> Result<NaiveDate> {
        Ok(self.get(name)?.parse()?)
    }

    pub fn number(&self, name: &str) -> Result<f64> {
        Ok(self.get(name)?.parse()?)
    }

    pub fn request(&self) -> Result<Option<u32>> {
        self.option_id("request")
    }

    pub fn option_id(&self, name: &str) -> Result<Option<u32>> {
        self.optional(name)
            .filter(|s| *s != "None")
            .map(|s| {
                Ok(s.trim_start_matches("Some(")
                    .trim_end_matches(')')
                    .parse()?)
            })
            .transpose()
    }

    pub fn option_date(&self, name: &str) -> Result<Option<NaiveDate>> {
        let v = self.get(name)?;
        if v == "None" {
            return Ok(None);
        }
        Ok(Some(
            v.trim_start_matches("Some(")
                .trim_end_matches(')')
                .parse()?,
        ))
    }

    pub fn season(day: NaiveDate) -> i32 {
        day.year() - i32::from(day.month() < 8)
    }

    pub fn writer(dir: &Path, file: &str, headers: &[&str]) -> Result<csv::Writer<std::fs::File>> {
        let mut writer = csv::Writer::from_path(dir.join(file))?;
        writer.write_record(headers)?;
        Ok(writer)
    }
}
