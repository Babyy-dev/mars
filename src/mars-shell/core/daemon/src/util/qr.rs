use tokio::process::Command;

pub(crate) async fn rows(text: &str) -> Option<Vec<String>> {
    let out = Command::new("qrencode")
        .args(["-t", "ASCII", "-m", "0", "-l", "M", "-o", "-", text])
        .output()
        .await
        .ok()
        .filter(|out| out.status.success())?;
    let ascii = String::from_utf8_lossy(&out.stdout);
    let rows: Vec<String> = ascii
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.chars().step_by(2).collect())
        .collect();
    let square = !rows.is_empty() && rows.iter().all(|r| r.chars().count() == rows.len());
    square.then_some(rows)
}
