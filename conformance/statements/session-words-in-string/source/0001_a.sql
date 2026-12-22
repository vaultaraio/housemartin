SELECT 'USE analytics', 'SET max_threads = 1', 'CREATE TEMPORARY TABLE scratch';
SELECT $$CREATE OR REPLACE TEMPORARY TABLE scratch$$;
'USE' analytics;
-- housemartin:irreversible
