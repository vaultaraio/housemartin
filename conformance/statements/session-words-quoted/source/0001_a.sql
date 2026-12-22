`USE` analytics;
"SET" max_threads = 1;
CREATE `TEMPORARY` TABLE scratch (id UInt64);
CREATE OR REPLACE "TEMPORARY" TABLE scratch (id UInt64);
-- housemartin:irreversible
