//! `vygr providers`: list search providers and their configuration status.

use clap::Args as ClapArgs;
use vygr_core::config::Config;
use vygr_core::VygrError;

use crate::output::GenericFormat;

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[arg(long, value_enum, default_value = "table")]
    pub format: GenericFormat,
}

pub fn run(args: Args, cfg: &Config) -> Result<(), VygrError> {
    let default_chain = cfg
        .default_provider
        .clone()
        .unwrap_or_else(|| "ddgs".to_string());

    let rows: Vec<serde_json::Value> = vygr_providers::BUILTIN
        .iter()
        .map(|id| {
            let env = vygr_providers::env_requirement(id);
            let requires = match *id {
                "searxng" => Some("base_url"),
                "donsetch" => Some("binary"),
                _ => None,
            };
            serde_json::json!({
                "id": id,
                "requires_env": env,
                "requires": requires,
                "ready": vygr_providers::ready(id, cfg),
                "in_default_chain": default_chain.split(',').any(|p| vygr_providers::canonical(p) == Some(*id)),
            })
        })
        .collect();

    match args.format {
        GenericFormat::Json => println!("{}", serde_json::to_string_pretty(&rows)?),
        GenericFormat::Table => {
            println!(
                "{:<8}  {:<18}  {:<8}  IN DEFAULT CHAIN",
                "ID", "REQUIRES", "READY"
            );
            println!("{}", "-".repeat(60));
            for row in &rows {
                let requires = row["requires_env"]
                    .as_str()
                    .or_else(|| row["requires"].as_str())
                    .unwrap_or("-");
                let ready = if row["ready"].as_bool().unwrap_or(false) {
                    "yes"
                } else {
                    "no"
                };
                let in_chain = if row["in_default_chain"].as_bool().unwrap_or(false) {
                    "yes"
                } else {
                    ""
                };
                println!(
                    "{:<8}  {:<18}  {:<8}  {}",
                    row["id"].as_str().unwrap_or("?"),
                    requires,
                    ready,
                    in_chain
                );
            }
            eprintln!("vygr: default chain: {default_chain}");
        }
    }
    Ok(())
}
