INSERT INTO t SETTINGS select = 1 SELECT 1;
INSERT INTO t SETTINGS a = 1, b = (1, 2) SELECT 1;
INSERT INTO t (a) SETTINGS async_insert = 0 FORMAT CSV;
INSERT INTO t SETTINGS a = map('x', 1), b.c = 2 SELECT format FROM f;
-- housemartin:irreversible
