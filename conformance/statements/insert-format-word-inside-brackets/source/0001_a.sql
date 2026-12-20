INSERT INTO {t:Identifier} SELECT max(format) FROM f;
EXPLAIN AST (INSERT INTO {t:Identifier} SELECT max(format) FROM f);
-- housemartin:irreversible
