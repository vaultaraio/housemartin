CREATE TABLE trades (id UInt64) ENGINE = MergeTree ORDER BY id;
CREATE TABLE IF NOT EXISTS quotes (id UInt64) ENGINE = MergeTree ORDER BY id;
CREATE OR REPLACE TABLE trades (id UInt64, note String) ENGINE = MergeTree ORDER BY id;
create or replace table quotes (id UInt64, note String) engine = MergeTree order by id;
CREATE OR REPLACE VIEW latest AS SELECT max(id) FROM trades;
CREATE DATABASE analytics;
-- housemartin:irreversible
