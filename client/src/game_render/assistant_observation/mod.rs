mod config;

pub(super) use config::{
    chat_config_report, efficiency_config_report, escape_config_report, medicine_config_report,
    meditation_config_report, wait_report,
};

#[cfg(test)]
mod tests;
