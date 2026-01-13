use protonbuddy_lib::models::Game;

pub fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...", &s[..max.saturating_sub(3)])
    }
}

pub fn human_size(size: Option<u64>) -> String {
    match size {
        Some(s) => format!("{:.1} GB", s as f64 / 1e9),
        None => "N/A".to_string(),
    }
}

pub fn human_playtime(minutes: Option<u32>) -> String {
    match minutes {
        Some(m) => format!("{}h", m as f64 / 60.0),
        None => "N/A".to_string(),
    }
}

pub fn print_game_table(games: &[Game]) {
    if games.is_empty() {
        println!("No games found.");
        return;
    }
    println!("{:<10} {:<35} {:<35} {:>12} {:>10} {:<30}", 
             "ID", "Name", "Path", "Size", "Playtime", "Launch Options");
    println!("{:-<10} {:-<35} {:-<35} {:-<12} {:-<10} {:-<30}", "", "", "", "", "", "");
    for game in games {
        let name = truncate(&game.name, 35);
        let path = truncate(&game.path, 35);
        let opts = game.launch_options.as_deref().unwrap_or("N/A").to_string();
        let opts_trunc = truncate(&opts, 30);
        println!("{:<10} {:<35} {:<35} {:>12} {:>10} {:<30}", 
                 &game.id, name, path, human_size(game.size_on_disk), human_playtime(game.playtime_minutes), opts_trunc);
    }
}