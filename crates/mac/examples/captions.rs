//! `captions <file> <locale>`: writes down what is said in a file.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("available: {}", boncuk_mac::captions::available());
    match boncuk_mac::captions::make(std::path::Path::new(&args[1]), &args[2]) {
        Ok(lines) => lines.iter().for_each(|l| println!("{:6.2} {:6.2} {}", l.start, l.end, l.text)),
        Err(e) => println!("failed: {e}"),
    }
}
