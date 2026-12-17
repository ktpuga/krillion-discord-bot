use anyhow::{bail, Context, Result};
use chrono::{Days, NaiveDate};
use clap::{Parser, Subcommand};
use krillion_domain::Puzzle;
use krillion_storage::Storage;
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(about = "Validate, schedule, and publish Daily Dive puzzles")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Validate {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    Import {
        #[arg(long)]
        database_url: String,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    Schedule {
        #[arg(long)]
        start_date: NaiveDate,
        #[arg(long)]
        output: PathBuf,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if path.is_dir() {
        // Only direct children; nested source/schema files must not become puzzles accidentally.
        for entry in fs::read_dir(path).with_context(|| format!("Read {}", path.display()))? {
            let file = entry?.path();
            if file.is_file() && file.extension().is_some_and(|ext| ext == "json") {
                files.push(file);
            }
        }
    } else if path.is_file() {
        files.push(path.into());
    } else {
        bail!("Input does not exist: {}", path.display());
    }
    Ok(())
}

fn load(paths: &[PathBuf]) -> Result<Vec<Puzzle>> {
    let mut files = vec![];
    for path in paths {
        collect(path, &mut files)?;
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        bail!("No puzzle files found");
    }
    let mut ids = HashSet::new();
    let mut dates = HashSet::new();
    let mut puzzles = vec![];
    for file in files {
        let puzzle: Puzzle = serde_json::from_slice(&fs::read(&file)?)
            .with_context(|| format!("Parse {}", file.display()))?;
        puzzle
            .validate()
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("Validate {}", file.display()))?;
        if !ids.insert(puzzle.id.clone()) {
            bail!("Duplicate puzzle ID: {}", puzzle.id);
        }
        if !dates.insert(puzzle.date.clone()) {
            bail!("Duplicate date: {}", puzzle.date);
        }
        puzzles.push(puzzle);
    }
    puzzles.sort_by(|a, b| a.date.cmp(&b.date));
    Ok(puzzles)
}

fn schedule(mut puzzles: Vec<Puzzle>, start: NaiveDate, output: &Path) -> Result<usize> {
    let mut destinations = vec![];
    for (index, puzzle) in puzzles.iter_mut().enumerate() {
        let date = start
            .checked_add_days(Days::new(index as u64))
            .context("Date overflow")?;
        puzzle.date = date.to_string();
        puzzle.id = format!("daily-{}", puzzle.date);
        puzzle.validate().map_err(anyhow::Error::msg)?;
        let path = output.join(format!("{}.json", puzzle.date));
        if path.exists() {
            bail!("Refusing to overwrite {}", path.display());
        }
        destinations.push(path);
    }
    fs::create_dir_all(output)?;
    for (puzzle, path) in puzzles.iter().zip(destinations) {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(serde_json::to_string_pretty(puzzle)?.as_bytes())?;
        file.write_all(b"\n")?;
    }
    Ok(puzzles.len())
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Validate { paths } => {
            let puzzles = load(&paths)?;
            println!(
                "Validated {} puzzles ({} prompts).",
                puzzles.len(),
                puzzles.len() * 7
            );
        }
        Command::Import {
            database_url,
            paths,
        } => {
            let puzzles = load(&paths)?; // Validate the entire batch before any mutation.
            let storage = Storage::connect(&database_url).await?;
            for puzzle in &puzzles {
                let result = storage
                    .import_puzzle(puzzle)
                    .await
                    .with_context(|| format!("Publish {} ({})", puzzle.id, puzzle.date))?;
                println!("{} {}: {:?}", puzzle.date, puzzle.id, result);
            }
        }
        Command::Schedule {
            start_date,
            output,
            paths,
        } => {
            let count = schedule(load(&paths)?, start_date, &output)?;
            println!(
                "Scheduled {count} puzzles in {}. Validate and import to publish.",
                output.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pack() -> Vec<Puzzle> {
        load(&[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/launch-week")])
            .unwrap()
    }
    #[test]
    fn pack_has_49_valid_prompts() {
        let puzzles = pack();
        assert_eq!(puzzles.len(), 7);
        assert_eq!(puzzles.iter().map(|p| p.prompts.len()).sum::<usize>(), 49);
    }
    #[test]
    fn schedule_crosses_year_and_refuses_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let start = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert_eq!(schedule(pack(), start, dir.path()).unwrap(), 7);
        let loaded = load(&[dir.path().into()]).unwrap();
        assert_eq!(loaded.last().unwrap().date, "2027-01-05");
        assert!(schedule(pack(), start, dir.path()).is_err());
    }
    #[test]
    fn duplicate_ids_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let puzzles = pack();
        let p = &puzzles[0];
        fs::write(dir.path().join("a.json"), serde_json::to_vec(p).unwrap()).unwrap();
        fs::write(dir.path().join("b.json"), serde_json::to_vec(p).unwrap()).unwrap();
        assert!(load(&[dir.path().into()])
            .unwrap_err()
            .to_string()
            .contains("Duplicate puzzle ID"));
    }
}
