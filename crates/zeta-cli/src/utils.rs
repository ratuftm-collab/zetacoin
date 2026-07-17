use crate::error::CliResult;
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub enum OutputFormat {
    Human,
    Json,
    PrettyJson,
}

impl OutputFormat {
    pub fn format_value<T: Serialize>(&self, value: &T) -> CliResult<String> {
        match self {
            OutputFormat::Human => serde_json::to_string_pretty(value).map_err(Into::into),
            OutputFormat::Json => serde_json::to_string(value).map_err(Into::into),
            OutputFormat::PrettyJson => serde_json::to_string_pretty(value).map_err(Into::into),
        }
    }

    pub fn print_value<T: Serialize>(&self, value: &T) -> CliResult<()> {
        let output = self.format_value(value)?;
        println!("{}", output);
        Ok(())
    }
}
