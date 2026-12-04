use asterion_store::{canonical, Package};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        return Err("usage: inspect FILE | object FILE ID | range FILE ID START END".into());
    }
    let p = Package::open(&a[1])?;
    let rev = p.head("main")?;
    match a[0].as_str() {
        "inspect" if a.len() == 2 => println!("{}", canonical(&p.manifest(&rev)?)?),
        "object" if a.len() == 3 => println!("{}", canonical(&p.object(&rev, &a[2])?)?),
        "run" if a.len() >= 4 => {
            let deps = a[4..]
                .iter()
                .map(Package::open)
                .collect::<Result<Vec<_>, _>>()?;
            let environment = asterion_store::executor::Environment::new(&p, &deps)?;
            println!(
                "{}",
                canonical(&environment.run(&a[2], &serde_json::from_str(&a[3])?, 0)?)?
            );
        }
        "range" if a.len() == 5 => p.range(
            &rev,
            &a[2],
            a[3].parse()?,
            a[4].parse()?,
            std::io::stdout().lock(),
        )?,
        _ => return Err("invalid command".into()),
    }
    Ok(())
}
