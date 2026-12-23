CREATE DATABASE market;
CREATE TABLE market.trades (id UInt64) ENGINE = MergeTree ORDER BY id;
-- housemartin:down
DROP DATABASE market;
