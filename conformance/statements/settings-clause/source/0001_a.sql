CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id SETTINGS index_granularity = 4096;
ALTER TABLE trades ADD COLUMN note String SETTINGS alter_sync = 2;
SELECT 1 SETTINGS max_threads = 1;
-- housemartin:down
DROP TABLE trades SETTINGS max_table_size_to_drop = 0;
