use protonbuddy_lib::params::export_whitelist;

fn main() {
    let whitelist = export_whitelist();
    let json = serde_json::to_string_pretty(&whitelist).expect("serialize whitelist");
    println!("{}", json);
}
