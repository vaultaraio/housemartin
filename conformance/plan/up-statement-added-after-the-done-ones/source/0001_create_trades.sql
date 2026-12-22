CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
ALTER TABLE trades ADD COLUMN note String;
ALTER TABLE trades ADD COLUMN venue String;
-- housemartin:down
DROP TABLE trades;
