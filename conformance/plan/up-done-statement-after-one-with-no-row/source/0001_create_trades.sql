CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
ALTER TABLE trades ADD COLUMN note String;
-- housemartin:down
ALTER TABLE trades DROP COLUMN note;
DROP TABLE trades;
