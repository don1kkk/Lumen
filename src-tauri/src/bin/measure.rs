use lumen::Index;
use std::time::Instant;
fn main() {
    let t = Instant::now();
    let i = Index::new(
        (0..1_000_000)
            .map(|n| {
                format!(
                    "{}_{n:06}.{}",
                    [
                        "invoice",
                        "report",
                        "photo",
                        "project",
                        "отчёт",
                        "archive",
                        "notes"
                    ][n % 7],
                    ["jpg", "pdf", "txt", "rs", "zip"][n % 5]
                )
            })
            .collect(),
    );
    println!("generated + indexed {:?}", t.elapsed());
    for q in ["report_000001.pdf", "rpt123", "отч", "ph", "a"] {
        let mut times = vec![];
        let mut count = 0;
        for _ in 0..31 {
            let t = Instant::now();
            count = std::hint::black_box(i.search(q, 50)).len();
            times.push(t.elapsed())
        }
        times.sort();
        println!("{q} hits={count} p50 {:?} p95 {:?}", times[15], times[29])
    }
}
