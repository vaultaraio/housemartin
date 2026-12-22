-- USE analytics
SELECT 1;
/* SET max_threads = 1 */ SELECT 2;
CREATE /* TEMPORARY */ TABLE trades (id UInt64) ENGINE = Memory;
CREATE OR REPLACE -- TEMPORARY
TABLE quotes (id UInt64) ENGINE = Memory;
-- housemartin:irreversible
