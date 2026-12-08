use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SCM_NAME: &str = ".scm";

type AppResult<T> = Result<T, Box<dyn Error>>;
type FileMap = BTreeMap<String, Vec<String>>;


// Recursively collect absolute paths of visible regular files.
fn get_files(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            get_files(&entry.path(), files)?;
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn read_lines(path: impl AsRef<Path>) -> io::Result<Vec<String>> {
    Ok(fs::read_to_string(path)?
        .split_inclusive('\n')
        .map(|line| line.to_string())
        .collect())
}

fn snapshot() -> AppResult<FileMap> {
    let mut files = Vec::new();
    get_files(&env::current_dir()?, &mut files)?;
    let mut latest = FileMap::new();
    for path in files {
        let name = path.to_str().ok_or("File path is not valid UTF-8")?;
        latest.insert(name.to_string(), read_lines(&path)?);
    }
    Ok(latest)
}

fn load_scm() -> AppResult<Option<Value>> {
    match fs::read_to_string(SCM_NAME) {
        Ok(text) if text.trim().is_empty() => Ok(None),
        Ok(text) => Ok(Some(serde_json::from_str(&text)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn save_scm(scm: &Value) -> AppResult<()> {
    fs::write(SCM_NAME, serde_json::to_string_pretty(scm)?)?;
    Ok(())
}

fn sets_to_shorthand(i: usize, j: usize, ln: Vec<usize>, rn: Vec<usize>) -> String {
    fn side(i: usize, n: Vec<usize>) -> String {
        match n.len() {
            0 => format!("{}", i as u64),
            1 => format!("{}", n[0]),
            _ => format!("{},{}", n[n.len() - 1] as u64, n[0] as u64),
        }
    }
    let letter = match (&ln.len(), &rn.len()) {
        (0, _) => "a",
        (_, 0) => "d",
        (_, _) => "c",
    };
    format!("{}{}{}", side(i, ln), letter, side(j, rn))
}

// Produce normal diff
fn diff_lines(old: &[String], new: &[String]) -> Vec<String> {
    let (m, n) = (old.len(), new.len());
    let mut lcs = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            lcs[i][j] = if old[i] == new[j] {
                1 + lcs[i + 1][j + 1]
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }

    let mut diff = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m || j < n {
        if i < m && j < n && old[i] == new[j] {
            i += 1;
            j += 1;
            continue;
        }

        // Group adjacent insertions and deletions into one edit block.
        let (start_i, start_j) = (i, j);
        while i < m || j < n {
            if i < m && j < n && old[i] == new[j] {
                break;
            }
            if j == n || (i < m && lcs[i + 1][j] >= lcs[i][j + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }

        let ln = ((start_i + 1)..=i).rev().collect();
        let rn = ((start_j + 1)..=j).rev().collect();
        diff.push(sets_to_shorthand(start_i, start_j, ln, rn));
        for line in &old[start_i..i] {
            diff.push(format!("< {}", line));
        }
        if i > start_i && j > start_j {
            diff.push("---".to_string());
        }
        for line in &new[start_j..j] {
            diff.push(format!("> {}", line));
        }
    }
    diff
}

fn commit() -> AppResult<()> {
    let latest = snapshot()?;

    let mut scm = load_scm()?.unwrap_or_else(|| json!({
        "latest": {},
        "commit": []
    }));

    let previous: FileMap =
        serde_json::from_value(scm["latest"].clone())?;

    let mut init = FileMap::new();
    let mut diff = FileMap::new();

    for filename in previous.keys() {
        if !latest.contains_key(filename) {
            return Err(format!("Deleted file: {}", filename).into());
        }
    }

    for (filename, lines) in &latest {
        match previous.get(filename) {
            Some(old_lines) => {
                diff.insert(filename.clone(), diff_lines(old_lines, lines));
            }
            None => {
                init.insert(filename.clone(), lines.clone());
            }
        }
    }

    scm["latest"] = json!(latest);
    scm["commit"]
        .as_array_mut()
        .ok_or("Invalid commit history")?
        .push(json!({ "init": init, "diff": diff }));

    save_scm(&scm)?;
    println!("Commit created.");
    Ok(())
}


// Restore the latest saved snapshot
fn scrape(latest: &FileMap) -> AppResult<()> {
    for (filename, lines) in latest {
        if let Some(parent) = Path::new(filename).parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(filename, lines.concat())?;
    }

    Ok(())
}

fn apply_reverse_patch(lines: &mut Vec<String>, diff: &[String]) -> AppResult<()> {
    let mut block_end = diff.len();

    // Process diff blocks from bottom to top.
    while block_end > 0 {
        // Find the preceding diff header.
        let block_start = diff[..block_end]
            .iter()
            .rposition(|line| line.starts_with(|c: char| c.is_ascii_digit()))
            .ok_or("Missing diff header")?;

        let header = &diff[block_start];

        // Find the operation: a, d, or c.
        let op_index = header
            .find(|c: char| matches!(c, 'a' | 'd' | 'c'))
            .ok_or("Invalid diff operation")?;

        let operation = &header[op_index..op_index + 1];

        // Extract the right-hand side of the header.
        let right = &header[op_index + 1..];

        // Parse either a single line number or a range.
        let (first, last) = right.split_once(',').unwrap_or((right, right));

        let first: usize = first.parse()?;
        let last: usize = last.parse()?;

        let mut old_lines = Vec::new();
        let mut new_lines = Vec::new();

        // Collect the original and replacement lines.
        for entry in &diff[block_start + 1..block_end] {
            if let Some(line) = entry.strip_prefix("< ") {
                old_lines.push(line.to_string());
            } else if let Some(line) = entry.strip_prefix("> ") {
                new_lines.push(line.to_string());
            } else if entry != "---" {
                return Err("Invalid diff entry".into());
            }
        }

        // Determine which range in the current file to replace.
        let range = match operation {
            "d" if first == last => first..first,

            "a" | "c" if first > 0 && first <= last => first - 1..last,

            _ => return Err("Invalid diff range".into()),
        };

        // Make sure the current lines match the patch.
        if lines.get(range.clone()) != Some(new_lines.as_slice()) {
            return Err("Patch does not match file contents".into());
        }

        // Replace the new lines with the original lines.
        drop(lines.splice(range, old_lines));

        // Move to the preceding diff block.
        block_end = block_start;
    }

    Ok(())
}

fn revert() -> AppResult<()> {
    let Some(mut scm) = load_scm()? else {
        println!("No commits to revert.");
        return Ok(());
    };

    let commits = scm["commit"]
        .as_array_mut()
        .ok_or("Invalid commit history")?;

    if commits.len() < 2 {
        println!("Cannot revert the initial commit.");
        return Ok(());
    }

    let last = commits.pop().unwrap();

    let diff: FileMap = serde_json::from_value(last["diff"].clone())?;
    let init: FileMap = serde_json::from_value(last["init"].clone())?;
    let mut latest: FileMap = serde_json::from_value(scm["latest"].clone())?;

    // Reverse each patch directly in memory.
    for (filename, changes) in &diff {
        let lines = latest.get_mut(filename).ok_or("Missing file")?;
        apply_reverse_patch(lines, changes)?;
    }

    // Restore the files to disk.
    scrape(&latest)?;

    // Stop tracking files introduced in the reverted commit.
    for filename in init.keys() {
        latest.remove(filename);
    }

    scm["latest"] = json!(latest);
    save_scm(&scm)?;

    println!("Reverted one commit.");
    Ok(())
}

fn main() -> AppResult<()> {
    match env::args().nth(1).as_deref() {
        Some("commit") => commit(),
        Some("revert") => revert(),
        _ => {
            println!("Usage: scm [commit|revert]");
            Ok(())
        }
    }
}
