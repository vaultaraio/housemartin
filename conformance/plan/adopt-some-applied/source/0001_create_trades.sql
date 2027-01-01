CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP TABLE trades;
