import assert from 'node:assert/strict';
import test from 'node:test';
import * as XLSX from 'xlsx';
import {
  buildClassesExportBase64,
  buildErrorReportBase64,
  buildFeesExportBase64,
  buildLibraryExportBase64,
  buildStaffExportBase64,
  buildStudentsExportBase64,
  buildSubjectsExportBase64,
  buildTemplateWorkbookBase64,
  normalizeHeaderKey,
  parseExcelBoolean,
  parseExcelDate,
  validateClassImportRows,
  validateFeeImportRows,
  validateLibraryImportRows,
  validateStaffImportRows,
  validateStudentImportRows,
  validateSubjectImportRows,
} from './excelImportExport.ts';

function base64ToArrayBuffer(b64) {
  const buf = Buffer.from(b64, 'base64');
  return buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength);
}

function aoaToArrayBuffer(headers, rows) {
  const wb = XLSX.utils.book_new();
  const ws = XLSX.utils.aoa_to_sheet([headers, ...rows]);
  XLSX.utils.book_append_sheet(wb, ws, 'Données');
  const b64 = XLSX.write(wb, { type: 'base64', bookType: 'xlsx' });
  return base64ToArrayBuffer(b64);
}

test('excelImportExport : normalisation des en-têtes, dates et booléens', () => {
  assert.equal(normalizeHeaderKey('Prénoms *'), 'prenoms');
  assert.equal(normalizeHeaderKey('Sexe (M/F)'), 'sexe');

  assert.deepEqual(parseExcelDate('2024-09-16'), { value: '2024-09-16', valid: true });
  assert.deepEqual(parseExcelDate('16/09/2024'), { value: '2024-09-16', valid: true });
  // 45123 en numéro de série Excel -> date ISO valide
  const serial = parseExcelDate(45123);
  assert.equal(serial.valid, true);
  assert.match(serial.value, /^\d{4}-\d{2}-\d{2}$/);
  assert.equal(parseExcelDate('31/02/2024').valid, false);

  assert.deepEqual(parseExcelBoolean('Oui'), { value: true, valid: true });
  assert.deepEqual(parseExcelBoolean('non'), { value: false, valid: true });
  assert.deepEqual(parseExcelBoolean(1), { value: true, valid: true });
  assert.equal(parseExcelBoolean('peut-être').valid, false);
});

test('excelImportExport : les modèles staff et classes ignorent la ligne EXEMPLE', () => {
  const staffTpl = buildTemplateWorkbookBase64('staff');
  const staffPreview = validateStaffImportRows(base64ToArrayBuffer(staffTpl), []);
  assert.equal(staffPreview.length, 0);

  const classTpl = buildTemplateWorkbookBase64('classes', {
    sections: [{ id: 'sec-1', name: 'Collège' }],
    levels: [{ id: 'lvl-1', section_id: 'sec-1', name: '6ème' }],
    series: [],
    staff: [{ id: 'st-1', matricule: 'PER-0001', nom: 'Mensah', prenoms: 'Koffi', email: 'koffi@ecole.tg' }],
  });
  const classPreview = validateClassImportRows(base64ToArrayBuffer(classTpl), [], []);
  assert.equal(classPreview.length, 0);
});

test('excelImportExport : validation et export/ré-import du personnel', () => {
  const buf = aoaToArrayBuffer(
    ['Matricule', 'Nom *', 'Prénoms *', 'Sexe (M/F)', 'Téléphone principal', 'Email', 'Prof principal (Oui/Non)'],
    [
      ['PER-0001', 'Koffi', 'Amina', 'Féminin', '0022890112233', 'amina@ecole.tg', 'Oui'],
      ['', 'Adjo', 'Kodjo', 'Masculin', '90001122', 'kodjo@ecole.tg', 'Non'],
      ['PER-0001', '', 'Inconnu', 'X', '90000000', 'bad-email', 'Oui'],
    ],
  );

  const preview = validateStaffImportRows(buf, [
    { id: 'st-1', matricule: 'PER-0001', nom: 'Koffi', prenoms: 'Amina', email: 'amina@ecole.tg' },
  ]);

  assert.equal(preview.length, 3);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[0].data.sexe, 'F');
  assert.equal(preview[0].data.telephone_principal, '0022890112233');
  assert.equal(preview[0].data.est_prof_principal, true);

  assert.equal(preview[1].status, 'create');
  assert.equal(preview[1].data.sexe, 'M');

  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors.some((e) => e.includes('Nom obligatoire')));
  assert.ok(preview[2].errors.some((e) => e.includes('Matricule en double')));
  assert.ok(preview[2].errors.some((e) => e.includes('Email invalide')));

  const errB64 = buildErrorReportBase64('staff', [preview[2]]);
  const errWb = XLSX.read(base64ToArrayBuffer(errB64), { type: 'array' });
  assert.ok(errWb.SheetNames.includes('Lignes en erreur'));

  const expB64 = buildStaffExportBase64([
    {
      matricule: 'PER-0002',
      nom: 'Sossou',
      prenoms: 'Yao',
      sexe: 'M',
      email: 'yao@ecole.tg',
      est_prof_principal: true,
      est_responsable_classe: false,
      statut_administratif: 'Actif',
      est_actif: true,
    },
  ]);
  const roundTrip = validateStaffImportRows(base64ToArrayBuffer(expB64), []);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].status, 'create');
  assert.equal(roundTrip[0].data.nom, 'Sossou');
  assert.equal(roundTrip[0].data.est_prof_principal, true);
});

test('excelImportExport : validation et export/ré-import des classes', () => {
  const buf = aoaToArrayBuffer(
    ['Nom classe *', 'Section / Cycle', 'Niveau', 'Série', 'Professeur titulaire (Email ou Matricule)'],
    [
      ['6ème A', 'Collège', '6ème', '', 'PER-0001'],
      ['Tle D1', 'Lycée', 'Terminale', 'D', 'prof@ecole.tg'],
      ['Sans Niveau', 'Lycée', '', 'D', ''],
      ['Mauvais Prof', 'Collège', '5ème', '', 'INCONNU'],
    ],
  );

  const staff = [
    { id: 'st-1', matricule: 'PER-0001', nom: 'Mensah', prenoms: 'Koffi', email: 'prof@ecole.tg' },
  ];
  const preview = validateClassImportRows(
    buf,
    [{ id: 'cls-1', name: '6ème A', level: '6ème' }],
    staff,
  );

  assert.equal(preview.length, 4);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[1].status, 'create');
  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors[0].includes('niveau'));
  assert.equal(preview[3].status, 'error');
  assert.ok(preview[3].errors[0].includes('introuvable'));

  const expB64 = buildClassesExportBase64(
    [{ id: 'cls-1', name: 'Tle D1', level: 'Terminale', level_id: 'lvl-tle', series_id: 'ser-d', homeroom_teacher_id: 'st-1' }],
    {
      sections: [{ id: 'sec-l', name: 'Lycée' }],
      levels: [{ id: 'lvl-tle', section_id: 'sec-l', name: 'Terminale' }],
      series: [{ id: 'ser-d', level_id: 'lvl-tle', name: 'D' }],
      staff,
    },
  );
  const roundTrip = validateClassImportRows(base64ToArrayBuffer(expB64), [], staff);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].status, 'create');
  assert.equal(roundTrip[0].data.section_name, 'Lycée');
  assert.equal(roundTrip[0].data.series_name, 'D');
  assert.equal(roundTrip[0].data.homeroom_teacher_ref, 'PER-0001');
});

test('excelImportExport : validation, modèles et export/ré-import des matières', () => {
  const classes = [
    { id: 'cls-6a', name: '6ème A', level: '6ème' },
    { id: 'cls-tle', name: 'Tle D1', level: 'Terminale' },
  ];
  const staff = [
    { id: 'st-1', matricule: 'PER-0001', nom: 'Mensah', prenoms: 'Koffi', email: 'prof@ecole.tg' },
  ];

  // La ligne EXEMPLE - du modèle doit être ignorée automatiquement
  const tplB64 = buildTemplateWorkbookBase64('subjects', { classes, staff });
  assert.deepEqual(
    validateSubjectImportRows(base64ToArrayBuffer(tplB64), classes, [], staff),
    [],
  );

  const buf = aoaToArrayBuffer(
    [
      'Nom matière *',
      'Code matière',
      'Classe *',
      'Coefficient *',
      'Heures / semaine',
      'Type matière',
      'Obligatoire (Oui/Non)',
      'Professeur (Email ou Matricule)',
      'Couleur',
    ],
    [
      ['Mathématiques', 'MATH', '6ème A', 4, 5, 'Fondamentale', 'Oui', 'PER-0001', '#2383e2'],
      ['SVT', '', 'Tle D1', '2,5', '', 'Complémentaire', 'Non', 'prof@ecole.tg', ''],
      ['Mathématiques', 'MATH', '6ème A', 3, '', '', '', '', ''], // doublon fichier
      ['Anglais', 'ANG', 'Classe Fantôme', 2, '', '', '', '', ''], // classe absente
      ['Histoire', 'HIS', '6ème A', 0, '', '', '', '', ''], // coefficient invalide
      ['EPS', 'EPS', '6ème A', 1, '', '', '', 'INCONNU', ''], // prof introuvable
    ],
  );

  const existingClassSubjects = [
    {
      id: 'cs-1',
      class_id: 'cls-6a',
      subject_id: 'sub-math',
      class_name: '6ème A',
      subject_name: 'Mathématiques',
      subject_code: 'MATH',
      teacher_id: 'st-1',
      coefficient: 4,
      weekly_hours: 5,
      subject_type: 'Fondamentale',
      is_mandatory: true,
    },
  ];

  const preview = validateSubjectImportRows(buf, classes, existingClassSubjects, staff);
  assert.equal(preview.length, 6);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[1].status, 'create');
  assert.equal(preview[1].data.coefficient, 2.5);
  assert.equal(preview[1].data.is_mandatory, false);
  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors[0].includes('Doublon'));
  assert.equal(preview[3].status, 'error');
  assert.ok(preview[3].errors[0].includes('Classe introuvable'));
  assert.equal(preview[4].status, 'error');
  assert.ok(preview[4].errors[0].includes('Coefficient invalide'));
  assert.equal(preview[5].status, 'error');
  assert.ok(preview[5].errors[0].includes('Professeur introuvable'));

  const expB64 = buildSubjectsExportBase64(existingClassSubjects, { classes, staff });
  const roundTrip = validateSubjectImportRows(base64ToArrayBuffer(expB64), classes, [], staff);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].status, 'create');
  assert.equal(roundTrip[0].data.subject_name, 'Mathématiques');
  assert.equal(roundTrip[0].data.teacher_ref, 'PER-0001');
});

test('excelImportExport : validation, modèles et export/ré-import des élèves', () => {
  const classes = [
    { id: 'cls-6a', name: '6ème A', level: '6ème' },
    { id: 'cls-5a', name: '5ème A', level: '5ème' },
  ];

  // La ligne EXEMPLE - du modèle doit être ignorée automatiquement
  const tplB64 = buildTemplateWorkbookBase64('students', { classes });
  assert.deepEqual(validateStudentImportRows(base64ToArrayBuffer(tplB64), [], classes), []);

  const buf = aoaToArrayBuffer(
    [
      'Matricule',
      'Nom *',
      'Prénoms *',
      'Sexe (M/F)',
      'Date naissance',
      'Lieu de naissance',
      'Classe *',
      'Type inscription',
      'Téléphone élève',
      'Téléphone parent',
      'Email parent',
    ],
    [
      ['EL-0001', 'Agbo', 'Kossi', 'M', '21/03/2012', 'Lomé', '6ème A', 'Redoublant', '0022890123456', '0022891000000', 'parent@ecole.tg'],
      ['', 'Lawson', 'Afi', 'Féminin', '2013-05-14', 'Kara', '5ème A', 'Transfert', '', '', ''],
      ['EL-0001', 'Doublon', 'Mat', 'M', '', '', '6ème A', 'NOUVEAU', '', '', ''], // matricule en double
      ['EL-0099', 'Bad', 'Class', 'M', '', '', 'Terminale Z', 'Invalide', '', '', 'mauvais_email'], // classe + type + email invalides
    ],
  );

  const existingStudents = [
    {
      id: 'enr-1',
      student_id: 'stu-1',
      class_id: 'cls-6a',
      class_name: '6ème A',
      matricule: 'EL-0001',
      first_name: 'Kossi',
      last_name: 'Agbo',
      birth_date: '2012-03-21',
      gender: 'M',
      enrollment_type: 'NEW',
    },
  ];

  const preview = validateStudentImportRows(buf, existingStudents, classes);
  assert.equal(preview.length, 4);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[0].data.birth_date, '2012-03-21');
  assert.equal(preview[0].data.enrollment_type, 'REPEAT');
  assert.equal(preview[0].data.phone, '0022890123456');
  assert.equal(preview[1].status, 'create');
  assert.equal(preview[1].data.gender, 'F');
  assert.equal(preview[1].data.enrollment_type, 'TRANSFER');
  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors[0].includes('Matricule en double'));
  assert.equal(preview[3].status, 'error');
  assert.equal(preview[3].errors.length, 3);

  const expB64 = buildStudentsExportBase64(existingStudents);
  const roundTrip = validateStudentImportRows(base64ToArrayBuffer(expB64), [], classes);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].status, 'create');
  assert.equal(roundTrip[0].data.matricule, 'EL-0001');
  assert.equal(roundTrip[0].data.class_name, '6ème A');
});

test('excelImportExport : validation, modèles et export/ré-import des tarifs', () => {
  const classes = [{ id: 'cls-6a', name: '6ème A', level: '6ème' }];

  const tplB64 = buildTemplateWorkbookBase64('fees', { classes });
  assert.deepEqual(validateFeeImportRows(base64ToArrayBuffer(tplB64), [], classes), []);

  const buf = aoaToArrayBuffer(
    [
      'Libellé *',
      'Montant *',
      'Type de frais',
      'Portée',
      'Classe (si portée CLASS)',
      'Niveau (si portée LEVEL)',
      "Date d'échéance",
      'Obligatoire (Oui/Non)',
    ],
    [
      ['Inscription', 15000, 'INSCRIPTION', 'ALL', '', '', '15/10/2026', 'Oui'],
      ['Scolarité 6ème A', 45000, 'Scolarité', 'Classe', '6ème A', '', '2026-11-15', 'Oui'],
      ['Tarif Erreur', 0, '', 'CLASS', 'Classe Inconnue', '', '', 'Non'],
      ['Niveau manquant', 10000, '', 'LEVEL', '', '', '', 'Oui'],
    ],
  );

  const existingFees = [
    {
      id: 'fee-1',
      name: 'Inscription',
      amount: 15000,
      fee_type: 'INSCRIPTION',
      applies_to: 'ALL',
      is_mandatory: true,
    },
  ];

  const preview = validateFeeImportRows(buf, existingFees, classes);
  assert.equal(preview.length, 4);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[0].data.due_date, '2026-10-15');
  assert.equal(preview[1].status, 'create');
  assert.equal(preview[1].data.applies_to, 'CLASS');
  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors.some((e) => e.includes('Montant invalide')));
  assert.ok(preview[2].errors.some((e) => e.includes('Classe introuvable')));
  assert.equal(preview[3].status, 'error');
  assert.ok(preview[3].errors[0].includes('Niveau obligatoire'));

  const expB64 = buildFeesExportBase64([
    {
      id: 'fee-2',
      name: 'Cantine',
      amount: 25000,
      fee_type: 'CANTINE',
      applies_to: 'CLASS',
      class_id: 'cls-6a',
      class_name: '6ème A',
      due_date: '2026-12-01',
      is_mandatory: false,
    },
  ]);
  const roundTrip = validateFeeImportRows(base64ToArrayBuffer(expB64), [], classes);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].status, 'create');
  assert.equal(roundTrip[0].data.amount, 25000);
  assert.equal(roundTrip[0].data.is_mandatory, false);
});

test('excelImportExport : validation, modèles et export/ré-import du catalogue bibliothèque', () => {
  const tplB64 = buildTemplateWorkbookBase64('library', {
    libraryCategories: [{ id: 'cat-1', name: 'Roman' }],
  });
  assert.deepEqual(validateLibraryImportRows(base64ToArrayBuffer(tplB64), []), []);

  const buf = aoaToArrayBuffer(
    [
      'Titre *',
      'ISBN',
      'Auteur',
      'Catégorie',
      'Année publication',
      'Pages',
      'Consultation sur place (Oui/Non)',
      "Nombre d'exemplaires",
    ],
    [
      ['Les Misérables', '9782253096337', 'Victor Hugo', 'Roman', 1862, 512, 'Non', 4],
      ['Dictionnaire Larousse', '', 'Collectif', 'Référence', 2024, 1800, 'Oui', 2],
      ['Doublon ISBN', '9782253096337', 'Autre', '', 2020, 0, 'Oui', 1],
    ],
  );

  const existingBooks = [
    {
      id: 'bk-1',
      isbn: '9782253096337',
      title: 'Les Misérables',
      author: 'Victor Hugo',
      category_name: 'Roman',
      publication_year: 1862,
      pages: 512,
      is_reference: false,
      copy_count: 4,
    },
  ];

  const preview = validateLibraryImportRows(buf, existingBooks);
  assert.equal(preview.length, 3);
  assert.equal(preview[0].status, 'update');
  assert.equal(preview[0].data.copies_count, 4);
  assert.equal(preview[1].status, 'create');
  assert.equal(preview[1].data.is_reference, true);
  assert.equal(preview[2].status, 'error');
  assert.ok(preview[2].errors.some((e) => e.includes('ISBN en double')));
  assert.ok(preview[2].errors.some((e) => e.includes('pages invalide')));

  const expB64 = buildLibraryExportBase64(existingBooks);
  const roundTrip = validateLibraryImportRows(base64ToArrayBuffer(expB64), []);
  assert.equal(roundTrip.length, 1);
  assert.equal(roundTrip[0].data.isbn, '9782253096337');
  assert.equal(roundTrip[0].data.copies_count, 4);
});
