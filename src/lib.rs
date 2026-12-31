//! Emela Owl, an independent Emela linter. All source edits require an explicit --fix.

// Both builds use exactly the same rules. A 0.29 build selects the older
// driver at compile time and never retries a failed check with another version.
#[cfg(not(any(feature = "upstream", feature = "emela-0-29")))]
compile_error!("Select the upstream or emela-0-29 frontend.");
#[cfg(feature = "emela-0-29")]
extern crate emela_driver_029 as emela_driver;
#[cfg(feature = "emela-0-29")]
extern crate emela_pome_029 as emela_pome;
#[cfg(feature = "emela-0-29")]
extern crate emela_resolve_029 as emela_resolve;
#[cfg(feature = "emela-0-29")]
extern crate emela_syntax_029 as emela_syntax;
#[cfg(feature = "emela-0-29")]
extern crate emela_types_029 as emela_types;

#[cfg(feature = "emela-0-29")]
extern crate emela_lsp_029 as emela_lsp;
mod audit;
mod baseline;
mod config;
mod fix;
mod frontend;
mod git;
mod lsp;
mod output;
mod report;
mod rule;
mod rules;
mod sarif;
mod selfhost;
mod watch;

use std::ffi::OsString;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use report::{Finding, Report};
use rule::{Level, Rule};

const SCHEMA: u32 = 3;
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(feature = "emela-0-29")]
const EMELA_REVISION: &str = "6368ef09328cc3ebc7cb4a86939706775e00f9fc";
#[cfg(not(feature = "emela-0-29"))]
const EMELA_REVISION: &str = "705452537322d06b99d1714b9aeb0614c0b1860a";

// The installer and archives can use one executable for both command names.
// Keep the original --version prefix and LSP identity for old invocations.
fn cli_name() -> &'static str {
    static NAME: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let exe = std::env::args_os().next().unwrap_or_default();
        let name = std::path::Path::new(&exe)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let name = name.to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "emela-lint" | "emela-lint-0.29" => "emela-lint",
            _ => "emela-owl",
        }
    })
}

fn long_version() -> &'static str {
    static LONG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let frontend = if cfg!(feature = "emela-0-29") {
        "0.29.3"
    } else {
        "0.30.0-dev"
    };
    LONG.get_or_init(|| format!("{VERSION} (Emela {frontend} {EMELA_REVISION})"))
}

#[derive(Parser, Debug, Default, Clone)]
#[command(
    name = cli_name(),
    version,
    long_version = long_version(),
    about,
    after_help = "Examples:
  emela-owl --review --json .
  emela-owl --selfhost /trusted/emela-selfhost --review --complexity .
  emela-owl --official --review --json .
  emela-owl --audit-suppressions --config emela-owl.toml --diff main .
  emela-owl --review --diff main --new-only --complexity .
  emela-owl --review --config emela-owl.toml --sarif .
  emela-owl --review --write-baseline findings.json .
  emela-owl --deny-review --baseline findings.json --new-only .
  emela-owl --explain EL601
  emela-owl --fix-dry-run src/lib.emel
  emela-owl --review --watch --json-lines .
  emela-owl --lsp --review
  emela-owl --only EL103,EL104 --deny-review src/lib.emel
  emela-owl --json - < snippet.emel

Only --fix edits source files. Preview EL207, EL309 and EL619 with --fix-dry-run.
Use --experimental-<name> to enable an Emela feature for this run.
Exit 0: no blocking findings. Exit 1: blocking findings. Exit 2: inspection incomplete.
Compiler errors are incomplete here. Only --deny-official gates official warnings.
--official uses the embedded Emela lint stage (check on 0.29.3). EL filters apply only to EL rules."
)]
struct Args {
    /// Pome, source file, or - for one isolated UTF-8 module [default: .]
    path: Option<PathBuf>,
    /// Run Node on ROOT/seed/emelac.mjs with ROOT/lib and syntax checks EL005/EL407.
    /// Specify only a trusted toolchain. Project tests are compiled, never executed.
    #[arg(long, value_name = "ROOT", conflicts_with_all = [
        "lsp", "watch", "diff", "baseline", "write_baseline", "new_only", "official",
        "deny_official", "fix", "fix_dry_run", "list_rules", "explain", "config",
        "audit_suppressions", "sarif",
    ])]
    selfhost: Option<PathBuf>,
    /// Emit one machine-readable document
    #[arg(long)]
    json: bool,
    /// Include all available optional findings without making them blocking
    #[arg(long)]
    review: bool,
    /// Same checks as --review. No AI service or network is used
    #[arg(long)]
    ai_review: bool,
    /// Include official Emela lint warnings (official check warnings on 0.29.3)
    #[arg(long, conflicts_with_all = ["list_rules", "explain"])]
    official: bool,
    /// Include official warnings and make them blocking (implies --official)
    #[arg(long, conflicts_with_all = ["list_rules", "explain"])]
    deny_official: bool,
    /// Audit --ignore and saved --new-only suppressions, including unapproved ones (implies --review)
    #[arg(long, conflicts_with_all = ["list_rules", "explain", "lsp"])]
    audit_suppressions: bool,
    /// Compare project sources to the common ancestor of HEAD and this local Git ref
    #[arg(long, value_name = "REF")]
    diff: Option<String>,
    /// Also show decision complexity and nesting for each function
    #[arg(long)]
    complexity: bool,
    /// Include optional findings and make the selected ones blocking
    #[arg(long)]
    deny_review: bool,
    /// Select only these rule IDs, including optional ones
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "ID,...",
        conflicts_with = "ignore"
    )]
    only: Vec<Rule>,
    /// Suppress selected rules and report how many findings were ignored
    #[arg(long, value_delimiter = ',', value_name = "ID,...")]
    ignore: Vec<Rule>,
    /// Show at most N diagnostics without changing counts or exit status
    #[arg(long, value_name = "N")]
    limit: Option<NonZeroUsize>,
    /// Explain a single rule with its verified example and counterexample
    #[arg(
        long, value_name = "ID",
        conflicts_with_all = [
            "list_rules", "path", "only", "ignore", "config", "review", "ai_review",
            "deny_review", "diff", "complexity", "limit"
        ]
    )]
    explain: Option<Rule>,
    /// Save counts of selected complete static findings before the display limit
    #[arg(
        long, value_name = "FILE",
        conflicts_with_all = [
            "list_rules", "explain", "baseline", "new_only"
        ]
    )]
    write_baseline: Option<PathBuf>,
    /// Compare with a saved static report and show added, existing and resolved counts
    #[arg(long, value_name = "FILE", conflicts_with_all = ["list_rules", "explain"])]
    baseline: Option<PathBuf>,
    /// Only display and gate new findings (with --baseline or --diff)
    #[arg(long, conflicts_with_all = ["list_rules", "explain"])]
    new_only: bool,
    /// Emit one SARIF 2.1.0 log
    #[arg(long, conflicts_with_all = ["json", "list_rules", "explain"])]
    sarif: bool,
    /// Preview verified simplifications without writing files (implies --review)
    #[arg(
        long,
        conflicts_with_all = [
            "fix", "write_baseline", "baseline", "new_only", "diff", "sarif",
            "list_rules", "explain"
        ]
    )]
    fix_dry_run: bool,
    /// Apply verified simplifications to project sources (implies --review)
    #[arg(
        long,
        conflicts_with_all = [
            "write_baseline", "baseline", "new_only", "diff", "sarif", "list_rules",
            "explain"
        ]
    )]
    fix: bool,
    /// Recheck local source, dependencies and policy on change. Stop with Ctrl-C
    #[arg(
        long,
        conflicts_with_all = [
            "diff", "json", "sarif", "write_baseline", "fix", "fix_dry_run", "list_rules",
            "explain"
        ]
    )]
    watch: bool,
    /// Stream one complete JSON document per --watch inspection
    #[arg(long, requires = "watch")]
    json_lines: bool,
    /// Serve Emela lint diagnostics on standard input/output using LSP
    #[arg(
        long,
        conflicts_with_all = [
            "path", "json", "sarif", "watch", "json_lines", "baseline", "write_baseline",
            "new_only", "fix", "fix_dry_run", "list_rules", "explain", "limit", "diff",
            "complexity"
        ]
    )]
    lsp: bool,
    /// Read explicit project policy from a TOML file
    #[arg(long, value_name = "FILE", conflicts_with = "list_rules")]
    config: Option<PathBuf>,
    #[arg(skip)]
    policy: config::Config,
    /// Show the rule catalogue without loading a project
    #[arg(
        long,
        conflicts_with_all = ["path", "review", "ai_review", "deny_review", "only", "ignore", "limit", "diff", "complexity"]
    )]
    list_rules: bool,
}

impl Args {
    fn audit(&self) -> bool {
        !self.lsp
            && (self.audit_suppressions
                || !self.policy.exception.is_empty()
                || self.only.iter().any(|r| r.is_audit()))
    }

    fn audit_only(&self) -> bool {
        !self.only.is_empty() && self.only.iter().all(|r| r.is_audit())
    }

    fn official_mode(&self) -> &'static str {
        if !(self.official || self.deny_official) {
            "off"
        } else if cfg!(feature = "emela-0-29") {
            "check"
        } else {
            "lint"
        }
    }
}

fn catalogue(out: &mut impl Write, json: bool, explain: Option<Rule>) -> io::Result<()> {
    let rules = Rule::ALL
        .iter()
        .filter(|&&r| explain.is_none_or(|x| x == r))
        .map(|r| r.describe());
    let rows: &[(&str, &str, &str, usize, &str)] =
        include!(concat!(env!("OUT_DIR"), "/examples.rs"));
    let examples = rows
        .iter()
        .filter(|row| explain.is_some_and(|r| r.describe().id == row.0));
    if json {
        let mut value = serde_json::json!({
            "schema_version": SCHEMA,
            "tool_version": VERSION,
            "emela_revision": EMELA_REVISION,
            "rules": rules.collect::<Vec<_>>(),
        });
        if explain.is_some() {
            value["examples"] = serde_json::Value::Array(
                examples
                    .map(|(_, kind, file, line, code)| {
                        serde_json::json!({
                            "kind":kind,"path":file,"line":line,"source":code
                        })
                    })
                    .collect(),
            );
        }
        serde_json::to_writer(&mut *out, &value)?;
        writeln!(out)
    } else {
        for r in rules {
            let group = if r.requires_audit {
                "audit"
            } else if r.requires_diff {
                "diff"
            } else if r.level == Level::Review {
                "review"
            } else {
                "default"
            };
            writeln!(
                out,
                "{}  {group:7}  {}\n  {}\n  help: {}",
                r.id, r.name, r.message, r.hint
            )?;
            if let Some(key) = r.id.parse::<Rule>().ok().and_then(Rule::config_key) {
                writeln!(out, "  requires --config with {key}")?;
            }
            if r.requires_project {
                writeln!(out, "  requires a Pome project")?;
            }
        }
        for (_, kind, file, line, code) in examples {
            writeln!(out, "  {kind}  {file}:{line}")?;
            for row in code.lines() {
                writeln!(out, "    {row}")?;
            }
        }
        Ok(())
    }
}

fn invoke(out: &mut impl Write) -> io::Result<u8> {
    // Keep Emela's --experimental-<name> spelling, respecting the end of options.
    let mut experimental = Vec::new();
    let mut options = true;
    let mut json = false;
    let mut as_sarif = false;
    let args: Vec<OsString> = std::env::args_os()
        .filter(|arg| {
            if arg == "--" {
                options = false;
            }
            if options {
                json |= arg == "--json" || arg == "--json-lines";
                as_sarif |= arg == "--sarif";
                if let Some(name) = arg
                    .to_str()
                    .and_then(|s| s.strip_prefix(emela_driver::FLAG_PREFIX))
                    && !name.is_empty()
                    && !name.contains('=')
                {
                    experimental.push(name.to_owned());
                    return false;
                }
            }
            true
        })
        .collect();
    let mut args = match Args::try_parse_from(args) {
        Ok(args) => args,
        Err(e) if !e.use_stderr() => {
            write!(out, "{e}")?;
            return Ok(0);
        }
        Err(e) => {
            let mut report = Report::new(&Args::default());
            report.fail(Finding::error(
                "CLI001",
                e.to_string().lines().next().unwrap_or("Invalid arguments."),
                "See --help and --list-rules.",
            ));
            report.finish(None);
            if as_sarif && !json {
                sarif::write(out, &report)?;
            } else {
                report.write(out, json)?;
            }
            return Ok(report.exit_code);
        }
    };
    if args.list_rules || args.explain.is_some() {
        catalogue(out, args.json, args.explain)?;
        return Ok(0);
    }
    if args.lsp {
        return lsp::run(out, &args, &experimental);
    }
    if args.watch {
        return watch::run(out, &args, &experimental);
    }
    let mut report = inspect(&mut args, &experimental, &emela_driver::OsFs);
    if (args.fix || args.fix_dry_run) && report.complete {
        fix::process(&args, &experimental, &mut report);
    }
    finalize(&args, &mut report);
    if args.sarif {
        sarif::write(out, &report)?;
    } else {
        report.write(out, args.json)?;
    }
    Ok(report.exit_code)
}

fn finalize(args: &Args, report: &mut Report) {
    baseline::process(args, report);
    audit::process(args, report);
    report.finish(args.limit.map(NonZeroUsize::get));
}

fn inspect(args: &mut Args, experimental: &[String], fs: &dyn emela_driver::FileSystem) -> Report {
    let policy_error = match config::load(&args.config) {
        Ok(policy) => {
            args.review |= policy.review || args.fix || args.fix_dry_run;
            args.policy = policy;
            args.review |= args.audit();
            None
        }
        Err(e) => Some(config::invalid(e)),
    };
    let mut report = Report::new(args);
    let path = args
        .path
        .as_deref()
        .unwrap_or_else(|| std::path::Path::new("."));
    if let Some(e) = policy_error {
        report.fail(e);
    } else if let Some(root) = &args.selfhost {
        selfhost::inspect(root, path, args, experimental, &mut report);
    } else if args.audit_only() && (args.fix || args.fix_dry_run || args.write_baseline.is_some()) {
        report.fail(Finding::error(
            "CLI001",
            "An audit-only selection cannot edit sources or save a baseline.",
            "Select the underlying source rules for this operation.",
        ));
    } else if args
        .ignore
        .iter()
        .any(|r| r.is_audit() || (*r == Rule::EL515 && args.audit()))
    {
        report.fail(Finding::error(
            "CLI001",
            "Suppression audit rules cannot be ignored.",
            "Remove EL701–EL704 from --ignore and keep EL515 enabled while auditing.",
        ));
    } else if args.lsp && args.only.iter().any(|r| r.is_audit()) {
        report.fail(Finding::error(
            "CLI001",
            "Suppression auditing is a CLI check.",
            "Run --audit-suppressions outside the language server.",
        ));
    } else if (args.fix || args.fix_dry_run) && path == std::path::Path::new("-") {
        report.fail(Finding::error(
            "CLI001",
            "Cannot edit stdin.",
            "Provide a file or Pome directory.",
        ));
    } else if args.new_only && args.baseline.is_none() && args.diff.is_none() {
        report.fail(Finding::error(
            "CLI001",
            "--new-only needs --baseline or --diff.",
            "Provide a saved report or local Git ref.",
        ));
    } else if let Some(key) = args.only.iter().find_map(|r| args.policy.missing(*r)) {
        report.fail(config::invalid(format!(
            "selected rule requires --config with {key}"
        )));
    } else if args.diff.is_none() && args.only.iter().any(|r| r.requires_diff()) {
        report.fail(Finding::error(
            "CLI001",
            "Selected comparison rules require --diff <REF>.",
            "Provide the local branch or commit to compare against.",
        ));
    } else if args.diff.is_some() && path == std::path::Path::new("-") {
        report.fail(Finding::error(
            "CLI001",
            "Git comparison cannot use stdin.",
            "Specify the project or an Emela file in its working tree.",
        ));
    } else {
        frontend::inspect(fs, path, experimental.to_vec(), &mut report);
    }
    report
}

/// Run the CLI with the current process arguments and standard streams.
pub fn run() -> ExitCode {
    // The parser and type checker recurse through nested user expressions.
    let run = std::thread::Builder::new()
        .name(cli_name().into())
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut out = io::BufWriter::new(io::stdout());
            let code = invoke(&mut out)?;
            out.flush()?;
            Ok::<_, io::Error>(code)
        });
    match run.and_then(|t| t.join().map_err(|_| io::Error::other("internal error"))?) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            if err.kind() != io::ErrorKind::BrokenPipe {
                eprintln!("{}: {err}", cli_name());
            }
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_rule_ships_both_examples_for_this_frontend() {
        let rows: &[(&str, &str, &str, usize, &str)] =
            include!(concat!(env!("OUT_DIR"), "/examples.rs"));
        for rule in Rule::ALL {
            let id = rule.describe().id;
            for kind in ["example", "counterexample"] {
                assert!(
                    rows.iter()
                        .any(|r| r.0 == id && r.1 == kind && !r.4.trim().is_empty()),
                    "{id} {kind}"
                );
            }
        }
    }
}
