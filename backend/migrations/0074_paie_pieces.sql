-- Migration 0074 (FR-HR-007) : pièce facultative d'une prime, d'une retenue, d'une
-- avance, d'une absence ou d'heures. Le motif d'une prime ou d'une retenue devient
-- exigé par l'API ; celles saisies avant gardent leur silence, on n'en invente pas.
ALTER TABLE contract_salary_components
    ADD COLUMN document_id uuid,
    ADD CONSTRAINT contract_salary_components_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id);
ALTER TABLE employee_advances
    ADD COLUMN document_id uuid,
    ADD CONSTRAINT employee_advances_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id);
ALTER TABLE payroll_variables
    ADD COLUMN document_id uuid,
    ADD CONSTRAINT payroll_variables_document_fk FOREIGN KEY (tenant_id, document_id)
        REFERENCES documents (tenant_id, id);
