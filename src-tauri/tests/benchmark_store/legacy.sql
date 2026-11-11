CREATE TABLE performances (
    game_id INTEGER, timestamp INTEGER, fps_avg REAL, params TEXT, notes TEXT
);
INSERT INTO performances VALUES(42,100,60.5,'OLD=private %command%','original notes');
INSERT INTO performances VALUES(99,200,30.0,'%command%','other game notes');
CREATE TABLE games_cache (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL,
    size_on_disk INTEGER, playtime_minutes INTEGER, last_played INTEGER,
    launch_options TEXT, state_flags INTEGER, buildid INTEGER,
    bytes_downloaded INTEGER, bytes_to_download INTEGER, dlss_json TEXT,
    is_installed INTEGER NOT NULL DEFAULT 1, cached_at INTEGER NOT NULL
);
INSERT INTO games_cache(id,name,path,dlss_json,cached_at)
VALUES('42','fixture','private-game','{"preserve":"upscaler state"}',10);
CREATE TABLE game_configurations (
    game_id TEXT PRIMARY KEY, toggles_json TEXT NOT NULL,
    custom_env_vars_json TEXT NOT NULL, custom_wrappers_json TEXT NOT NULL,
    custom_args_json TEXT NOT NULL, launch_options TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
INSERT INTO game_configurations VALUES('42','{}','[]','[]','[]','DXVK_ASYNC=1 %command%',10);
