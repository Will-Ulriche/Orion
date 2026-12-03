import * as XLSX from 'xlsx';

export type ImportModuleKey = 'staff' | 'classes' | 'subjects' | 'students' | 'fees' | 'library';
export type DuplicateMode = 'skip' | 'update';

export interface ColumnSpec {
  key: string;
  header: string;
  required?: boolean;
  format: string;
  description: string;
  example: string;
  aliases: string[];
}

export interface StaffImportRow {
  row_number: number;
  matricule: string | null;
  nom: string;
  prenoms: string;
  sexe: string | null;
  date_naissance: string | null;
  lieu_naissance: string | null;
  nationalite: string | null;
  situation_matrimoniale: string | null;
  nombre_enfants: number | null;
  telephone_principal: string | null;
  telephone_secondaire: string | null;
  email: string | null;
  adresse: string | null;
  type_personnel: string | null;
  fonction: string | null;
  statut_professionnel: string | null;
  categorie: string | null;
  grade: string | null;
  diplome_academique: string | null;
  diplome_professionnel: string | null;
  specialite: string | null;
  date_recrutement: string | null;
  matiere_principale: string | null;
  volume_horaire_hebdo: number | null;
  est_prof_principal: boolean;
  est_responsable_classe: boolean;
  statut_administratif: string;
  est_actif: boolean;
  observations: string | null;
}

export interface ClassImportRow {
  row_number: number;
  name: string;
  section_name: string | null;
  level_name: string | null;
  series_name: string | null;
  homeroom_teacher_ref: string | null;
}

export interface SubjectImportRow {
  row_number: number;
  subject_name: string;
  subject_code: string | null;
  class_name: string;
  coefficient: number;
  weekly_hours: number | null;
  subject_type: string | null;
  is_mandatory: boolean;
  teacher_ref: string | null;
  color: string | null;
}

export interface StudentImportRow {
  row_number: number;
  matricule: string | null;
  last_name: string;
  first_name: string;
  gender: string | null;
  birth_date: string | null;
  birth_place: string | null;
  class_name: string;
  enrollment_type: string;
  address: string | null;
  phone: string | null;
  parent_name: string | null;
  parent_phone: string | null;
  parent_email: string | null;
  blood_type: string | null;
  medical_notes: string | null;
}

export interface FeeImportRow {
  row_number: number;
  name: string;
  amount: number;
  fee_type: string;
  applies_to: string;
  class_name: string | null;
  level: string | null;
  due_date: string | null;
  is_mandatory: boolean;
}

export interface LibraryBookImportRow {
  row_number: number;
  title: string;
  isbn: string | null;
  author: string | null;
  category_name: string | null;
  publisher: string | null;
  publication_year: number | null;
  language: string | null;
  edition: string | null;
  pages: number | null;
  shelf_location: string | null;
  is_reference: boolean;
  copies_count: number;
  description: string | null;
}

export interface PreviewEntry<T> {
  rowNumber: number;
  status: 'create' | 'update' | 'error';
  errors: string[];
  raw: Record<string, string>;
  data: T;
  matchHint?: string;
}

export interface ImportRowError {
  row_number: number;
  label: string;
  reason: string;
}

export interface BatchImportReport {
  created: number;
  updated: number;
  skipped: number;
  sections_created?: number;
  levels_created?: number;
  series_created?: number;
  subjects_created?: number;
  enrollments_created?: number;
  categories_created?: number;
  copies_created?: number;
  errors: ImportRowError[];
}

export interface ExistingStaffSummary {
  id: string;
  matricule?: string | null;
  nom: string;
  prenoms: string;
  email?: string | null;
}

export interface ExistingClassSummary {
  id: string;
  name: string;
  level?: string | null;
  level_id?: string | null;
  series_id?: string | null;
  homeroom_teacher_id?: string | null;
}

export interface ExistingSubjectClassSummary {
  id: string;
  class_id: string;
  subject_id: string;
  class_name?: string | null;
  subject_name?: string | null;
  subject_code?: string | null;
  teacher_id?: string | null;
  coefficient: number;
  weekly_hours?: number | null;
  subject_type?: string | null;
  is_mandatory?: boolean | null;
}

export interface ExistingStudentSummary {
  id: string;
  student_id: string;
  class_id?: string | null;
  class_name?: string | null;
  matricule?: string | null;
  first_name?: string | null;
  last_name?: string | null;
  birth_date?: string | null;
  birth_place?: string | null;
  gender?: string | null;
  address?: string | null;
  phone?: string | null;
  parent_name?: string | null;
  parent_phone?: string | null;
  parent_email?: string | null;
  blood_type?: string | null;
  medical_notes?: string | null;
  enrollment_type?: string | null;
}

export interface ExistingFeeSummary {
  id: string;
  name: string;
  amount: number;
  fee_type: string;
  applies_to: string;
  class_id?: string | null;
  class_name?: string | null;
  level?: string | null;
  due_date?: string | null;
  is_mandatory: boolean;
}

export interface ExistingLibraryCategorySummary {
  id: string;
  name: string;
}

export interface ExistingLibraryBookSummary {
  id: string;
  category_id?: string | null;
  category_name?: string | null;
  isbn?: string | null;
  title: string;
  author?: string | null;
  publisher?: string | null;
  publication_year?: number | null;
  language?: string | null;
  edition?: string | null;
  pages?: number | null;
  description?: string | null;
  shelf_location?: string | null;
  is_reference: boolean;
  copy_count?: number;
}

export interface StructureReferences {
  sections?: Array<{ id: string; name: string }>;
  levels?: Array<{ id: string; section_id: string; name: string }>;
  series?: Array<{ id: string; level_id: string; name: string }>;
  classes?: Array<{ id: string; name: string }>;
  staff?: ExistingStaffSummary[];
  libraryCategories?: ExistingLibraryCategorySummary[];
}

export const STAFF_COLUMNS: ColumnSpec[] = [
  {
    key: 'matricule',
    header: 'Matricule',
    format: 'Texte (auto-généré si vide)',
    description: 'Identifiant unique interne du membre du personnel',
    example: 'EXEMPLE - PER-0001',
    aliases: ['matricule', 'code', 'id_personnel', 'num_matricule'],
  },
  {
    key: 'nom',
    header: 'Nom *',
    required: true,
    format: 'Texte obligatoire',
    description: 'Nom de famille',
    example: 'EXEMPLE - MENSAH',
    aliases: ['nom', 'nom_famille', 'last_name', 'lastname'],
  },
  {
    key: 'prenoms',
    header: 'Prénoms *',
    required: true,
    format: 'Texte obligatoire',
    description: 'Prénom(s)',
    example: 'Koffi Jean',
    aliases: ['prenoms', 'prenom', 'first_name', 'firstname'],
  },
  {
    key: 'sexe',
    header: 'Sexe (M/F)',
    format: 'M ou F',
    description: 'Genre (M pour Masculin, F pour Féminin)',
    example: 'M',
    aliases: ['sexe', 'genre', 'gender'],
  },
  {
    key: 'date_naissance',
    header: 'Date naissance',
    format: 'AAAA-MM-JJ ou JJ/MM/AAAA',
    description: 'Date de naissance',
    example: '1988-05-14',
    aliases: ['date_naissance', 'datenaissance', 'naissance', 'birth_date'],
  },
  {
    key: 'lieu_naissance',
    header: 'Lieu de naissance',
    format: 'Texte',
    description: 'Ville ou localité de naissance',
    example: 'Lomé',
    aliases: ['lieu_naissance', 'lieunaissance', 'birth_place'],
  },
  {
    key: 'nationalite',
    header: 'Nationalité',
    format: 'Texte',
    description: 'Nationalité',
    example: 'Togolaise',
    aliases: ['nationalite', 'pays'],
  },
  {
    key: 'situation_matrimoniale',
    header: 'Situation matrimoniale',
    format: 'Célibataire / Marié(e) / ...',
    description: 'Situation familiale',
    example: 'Marié(e)',
    aliases: ['situation_matrimoniale', 'situation', 'statut_matrimonial'],
  },
  {
    key: 'nombre_enfants',
    header: "Nombre d'enfants",
    format: 'Nombre entier',
    description: "Nombre d'enfants à charge",
    example: '2',
    aliases: ['nombre_enfants', 'enfants', 'nb_enfants'],
  },
  {
    key: 'telephone_principal',
    header: 'Téléphone principal',
    format: 'Texte',
    description: 'Numéro principal (les zéros initiaux sont conservés)',
    example: '+228 90 12 34 56',
    aliases: ['telephone_principal', 'telephone', 'tel', 'phone', 'telephone1'],
  },
  {
    key: 'telephone_secondaire',
    header: 'Téléphone secondaire',
    format: 'Texte',
    description: 'Numéro secondaire',
    example: '+228 99 00 11 22',
    aliases: ['telephone_secondaire', 'telephone2', 'tel2', 'phone_secondary'],
  },
  {
    key: 'email',
    header: 'Email',
    format: 'Email valide',
    description: 'Adresse email professionnelle ou personnelle',
    example: 'koffi.mensah@ecole.tg',
    aliases: ['email', 'mail', 'courriel'],
  },
  {
    key: 'adresse',
    header: 'Adresse',
    format: 'Texte',
    description: 'Adresse de résidence',
    example: 'Quartier Adidogomé, Lomé',
    aliases: ['adresse', 'address', 'quartier_residence'],
  },
  {
    key: 'type_personnel',
    header: 'Type personnel',
    format: 'Enseignant / Administratif / Direction / Technique',
    description: 'Catégorie globale de poste',
    example: 'Enseignant',
    aliases: ['type_personnel', 'type', 'categorie_personnel'],
  },
  {
    key: 'fonction',
    header: 'Fonction',
    format: 'Texte',
    description: 'Intitulé du poste (Professeur, Secrétaire, Comptable...)',
    example: 'Professeur certifié',
    aliases: ['fonction', 'poste', 'role'],
  },
  {
    key: 'statut_professionnel',
    header: 'Statut professionnel',
    format: 'Fonctionnaire / Contractuel / Vacataire',
    description: 'Statut contractuel',
    example: 'Contractuel',
    aliases: ['statut_professionnel', 'statut_pro', 'contrat'],
  },
  {
    key: 'categorie',
    header: 'Catégorie',
    format: 'Texte',
    description: 'Catégorie salariale ou administrative',
    example: 'A2',
    aliases: ['categorie'],
  },
  {
    key: 'grade',
    header: 'Grade',
    format: 'Texte',
    description: 'Grade administratif',
    example: 'PCE',
    aliases: ['grade'],
  },
  {
    key: 'diplome_academique',
    header: 'Diplôme académique',
    format: 'Texte',
    description: 'Dernier diplôme universitaire',
    example: 'Master Mathématiques',
    aliases: ['diplome_academique', 'diplome'],
  },
  {
    key: 'diplome_professionnel',
    header: 'Diplôme professionnel',
    format: 'Texte',
    description: 'Diplôme pédagogique ou professionnel',
    example: 'CAPES',
    aliases: ['diplome_professionnel'],
  },
  {
    key: 'specialite',
    header: 'Spécialité',
    format: 'Texte',
    description: 'Domaine ou spécialisation',
    example: 'Mathématiques Appliquées',
    aliases: ['specialite', 'domaine'],
  },
  {
    key: 'date_recrutement',
    header: 'Date recrutement',
    format: 'AAAA-MM-JJ ou JJ/MM/AAAA',
    description: "Date d'entrée dans l'établissement",
    example: '2022-09-15',
    aliases: ['date_recrutement', 'date_embauche'],
  },
  {
    key: 'matiere_principale',
    header: 'Matière principale',
    format: 'Texte',
    description: 'Matière principale enseignée',
    example: 'Mathématiques',
    aliases: ['matiere_principale', 'matiere', 'discipline'],
  },
  {
    key: 'volume_horaire_hebdo',
    header: 'Volume horaire hebdo',
    format: 'Nombre décimal',
    description: "Heures d'enseignement par semaine",
    example: '18',
    aliases: ['volume_horaire_hebdo', 'volume_horaire', 'heures_hebdo'],
  },
  {
    key: 'est_prof_principal',
    header: 'Prof principal (Oui/Non)',
    format: 'Oui ou Non',
    description: "Est professeur principal d'une classe",
    example: 'Oui',
    aliases: ['est_prof_principal', 'prof_principal', 'professeur_principal'],
  },
  {
    key: 'est_responsable_classe',
    header: 'Responsable classe (Oui/Non)',
    format: 'Oui ou Non',
    description: 'Est responsable pédagogique de classe',
    example: 'Non',
    aliases: ['est_responsable_classe', 'responsable_classe'],
  },
  {
    key: 'statut_administratif',
    header: 'Statut administratif',
    format: 'Actif / En congé / Détaché / Suspendu',
    description: 'Situation administrative actuelle (Actif par défaut)',
    example: 'Actif',
    aliases: ['statut_administratif', 'statut'],
  },
  {
    key: 'est_actif',
    header: 'Actif (Oui/Non)',
    format: 'Oui ou Non',
    description: 'Membre actuellement en service (Oui par défaut)',
    example: 'Oui',
    aliases: ['est_actif', 'actif'],
  },
  {
    key: 'observations',
    header: 'Observations',
    format: 'Texte libre',
    description: 'Notes administratives complémentaires',
    example: '',
    aliases: ['observations', 'remarques', 'notes'],
  },
];

export const CLASSES_COLUMNS: ColumnSpec[] = [
  {
    key: 'name',
    header: 'Nom classe *',
    required: true,
    format: 'Texte obligatoire',
    description: 'Nom exact de la classe pour l’année scolaire sélectionnée',
    example: 'EXEMPLE - 6ème A',
    aliases: ['nom_classe', 'classe', 'name', 'nom', 'libelle'],
  },
  {
    key: 'section_name',
    header: 'Section / Cycle',
    format: 'Texte (créé automatiquement si nouveau)',
    description: 'Ex: Collège, Lycée, Primaire',
    example: 'Collège',
    aliases: ['section', 'section_name', 'cycle'],
  },
  {
    key: 'level_name',
    header: 'Niveau',
    format: 'Texte (créé automatiquement si nouveau)',
    description: 'Ex: 6ème, 5ème, 2nde, Terminale',
    example: '6ème',
    aliases: ['niveau', 'level', 'level_name'],
  },
  {
    key: 'series_name',
    header: 'Série',
    format: 'Texte optionnel (créé automatiquement si nouveau)',
    description: 'Ex: A4, C, D, G2 (nécessite un Niveau)',
    example: '',
    aliases: ['serie', 'series', 'series_name'],
  },
  {
    key: 'homeroom_teacher_ref',
    header: 'Professeur titulaire (Email ou Matricule)',
    format: 'Matricule, email ou Nom Prénoms',
    description: 'Doit correspondre à un membre du personnel déjà enregistré',
    example: 'PER-0001',
    aliases: [
      'professeur_titulaire_email_ou_matricule',
      'professeur_titulaire',
      'prof_titulaire',
      'titulaire',
      'homeroom_teacher',
      'homeroom_teacher_ref',
    ],
  },
];

export const SUBJECTS_COLUMNS: ColumnSpec[] = [
  {
    key: 'subject_name',
    header: 'Matière *',
    required: true,
    format: 'Texte obligatoire',
    description: 'Nom de la matière (créée automatiquement si absente)',
    example: 'EXEMPLE - Mathématiques',
    aliases: ['matiere', 'subject_name', 'subject', 'nom_matiere', 'discipline'],
  },
  {
    key: 'subject_code',
    header: 'Code matière',
    format: 'Texte court (auto si vide)',
    description: 'Code interne (ex: MATH, FRA, SVT)',
    example: 'MATH',
    aliases: ['code_matiere', 'code', 'subject_code'],
  },
  {
    key: 'class_name',
    header: 'Classe *',
    required: true,
    format: 'Nom exact de classe existante',
    description: "Doit exister dans l'année scolaire active",
    example: '6ème A',
    aliases: ['classe', 'class_name', 'nom_classe'],
  },
  {
    key: 'coefficient',
    header: 'Coefficient *',
    required: true,
    format: 'Nombre > 0 (ex: 4 ou 2.5)',
    description: 'Coefficient de la matière dans cette classe',
    example: '4',
    aliases: ['coefficient', 'coef', 'coeff'],
  },
  {
    key: 'weekly_hours',
    header: 'Heures / semaine',
    format: 'Nombre décimal optionnel',
    description: 'Volume horaire hebdomadaire',
    example: '5',
    aliases: ['heures_semaine', 'heures_hebdo', 'weekly_hours', 'heures'],
  },
  {
    key: 'subject_type',
    header: 'Type matière',
    format: 'Fondamentale / Complémentaire / Optionnelle',
    description: 'Catégorie pédagogique',
    example: 'Fondamentale',
    aliases: ['type_matiere', 'subject_type', 'type'],
  },
  {
    key: 'is_mandatory',
    header: 'Obligatoire (Oui/Non)',
    format: 'Oui ou Non (Oui par défaut)',
    description: 'Matière obligatoire ou optionnelle',
    example: 'Oui',
    aliases: ['obligatoire', 'is_mandatory'],
  },
  {
    key: 'teacher_ref',
    header: 'Professeur (Email ou Matricule)',
    format: 'Matricule, email ou Nom Prénoms',
    description: 'Affecte directement le professeur à ce cours',
    example: 'PER-0001',
    aliases: ['professeur', 'prof', 'enseignant', 'teacher', 'teacher_ref'],
  },
  {
    key: 'color',
    header: 'Couleur',
    format: 'Code hex optionnel',
    description: 'Couleur d’affichage dans les emplois du temps',
    example: '#2383e2',
    aliases: ['couleur', 'color'],
  },
];

export const STUDENTS_COLUMNS: ColumnSpec[] = [
  {
    key: 'matricule',
    header: 'Matricule',
    format: 'Texte (auto-généré si vide)',
    description: "Identifiant unique de l'élève",
    example: 'EXEMPLE - EL-0001',
    aliases: ['matricule', 'code', 'id_eleve', 'num_matricule'],
  },
  {
    key: 'last_name',
    header: 'Nom *',
    required: true,
    format: 'Texte obligatoire',
    description: "Nom de famille de l'élève",
    example: 'EXEMPLE - AGBO',
    aliases: ['nom', 'nom_famille', 'last_name', 'lastname'],
  },
  {
    key: 'first_name',
    header: 'Prénoms *',
    required: true,
    format: 'Texte obligatoire',
    description: "Prénom(s) de l'élève",
    example: 'Kossi David',
    aliases: ['prenoms', 'prenom', 'first_name', 'firstname'],
  },
  {
    key: 'gender',
    header: 'Sexe (M/F)',
    format: 'M ou F',
    description: 'Genre (M pour Masculin, F pour Féminin)',
    example: 'M',
    aliases: ['sexe', 'genre', 'gender'],
  },
  {
    key: 'birth_date',
    header: 'Date naissance',
    format: 'AAAA-MM-JJ ou JJ/MM/AAAA',
    description: 'Date de naissance',
    example: '2012-03-21',
    aliases: ['date_naissance', 'naissance', 'birth_date'],
  },
  {
    key: 'birth_place',
    header: 'Lieu de naissance',
    format: 'Texte',
    description: 'Ville ou localité de naissance',
    example: 'Lomé',
    aliases: ['lieu_naissance', 'birth_place'],
  },
  {
    key: 'class_name',
    header: 'Classe *',
    required: true,
    format: 'Nom exact de classe existante',
    description: "Classe d'inscription pour l'année active",
    example: '6ème A',
    aliases: ['classe', 'class_name', 'nom_classe'],
  },
  {
    key: 'enrollment_type',
    header: 'Type inscription',
    format: 'NOUVEAU / REDOUBLANT / TRANSFERT',
    description: "Statut d'inscription (NOUVEAU par défaut)",
    example: 'NOUVEAU',
    aliases: ['type_inscription', 'enrollment_type', 'statut_inscription'],
  },
  {
    key: 'address',
    header: 'Adresse',
    format: 'Texte',
    description: "Adresse de résidence de l'élève",
    example: 'Quartier Tokoin, Lomé',
    aliases: ['adresse', 'address'],
  },
  {
    key: 'phone',
    header: 'Téléphone élève',
    format: 'Texte',
    description: "Numéro personnel de l'élève (optionnel)",
    example: '',
    aliases: ['telephone_eleve', 'telephone', 'phone', 'tel'],
  },
  {
    key: 'parent_name',
    header: 'Nom parent / tuteur',
    format: 'Texte',
    description: 'Nom complet du parent ou tuteur légal',
    example: 'AGBO Kokou',
    aliases: ['nom_parent_tuteur', 'nom_parent', 'parent_name', 'tuteur'],
  },
  {
    key: 'parent_phone',
    header: 'Téléphone parent',
    format: 'Texte',
    description: 'Numéro du parent ou tuteur',
    example: '+228 90 12 34 56',
    aliases: ['telephone_parent', 'tel_parent', 'parent_phone'],
  },
  {
    key: 'parent_email',
    header: 'Email parent',
    format: 'Email valide',
    description: 'Email du parent ou tuteur',
    example: 'parent.agbo@exemple.tg',
    aliases: ['email_parent', 'parent_email'],
  },
  {
    key: 'blood_type',
    header: 'Groupe sanguin',
    format: 'O+, A+, B+, AB+...',
    description: 'Groupe sanguin (information médicale)',
    example: 'O+',
    aliases: ['groupe_sanguin', 'blood_type'],
  },
  {
    key: 'medical_notes',
    header: 'Notes médicales',
    format: 'Texte libre',
    description: 'Allergies ou observations médicales utiles',
    example: '',
    aliases: ['notes_medicales', 'medical_notes', 'sante'],
  },
];

export const FEES_COLUMNS: ColumnSpec[] = [
  {
    key: 'name',
    header: 'Libellé *',
    required: true,
    format: 'Texte obligatoire',
    description: 'Nom du tarif ou frais (ex: Scolarité Tranche 1)',
    example: 'EXEMPLE - Frais de scolarité Tranche 1',
    aliases: ['libelle', 'nom', 'name', 'frais', 'tarif'],
  },
  {
    key: 'amount',
    header: 'Montant *',
    required: true,
    format: 'Entier > 0 (FCFA)',
    description: 'Montant dû pour ce frais',
    example: '45000',
    aliases: ['montant', 'amount', 'prix', 'tarif_montant'],
  },
  {
    key: 'fee_type',
    header: 'Type de frais',
    format: 'SCOLARITE / INSCRIPTION / CANTINE / TRANSPORT / EXAMEN / AUTRE',
    description: 'Catégorie du frais (SCOLARITE par défaut)',
    example: 'SCOLARITE',
    aliases: ['type_de_frais', 'type_frais', 'fee_type', 'type'],
  },
  {
    key: 'applies_to',
    header: 'Portée',
    format: 'ALL / CLASS / LEVEL (Tous / Classe / Niveau)',
    description: "Cible d'application : toute l'école, une classe précise ou un niveau",
    example: 'CLASS',
    aliases: ['portee', 'applies_to', 'cible', 'application'],
  },
  {
    key: 'class_name',
    header: 'Classe (si portée CLASS)',
    format: 'Nom exact de classe existante',
    description: 'Obligatoire si Portée = CLASS',
    example: '6ème A',
    aliases: ['classe', 'class_name', 'classe_si_portee_class'],
  },
  {
    key: 'level',
    header: 'Niveau (si portée LEVEL)',
    format: 'Texte (ex: 6ème, Terminale)',
    description: 'Obligatoire si Portée = LEVEL',
    example: '',
    aliases: ['niveau', 'level', 'niveau_si_portee_level'],
  },
  {
    key: 'due_date',
    header: "Date d'échéance",
    format: 'AAAA-MM-JJ ou JJ/MM/AAAA',
    description: 'Date limite de paiement recommandée',
    example: '2026-11-15',
    aliases: ['date_d_echeance', 'date_echeance', 'echeance', 'due_date'],
  },
  {
    key: 'is_mandatory',
    header: 'Obligatoire (Oui/Non)',
    format: 'Oui ou Non (Oui par défaut)',
    description: 'Frais obligatoire ou facultatif',
    example: 'Oui',
    aliases: ['obligatoire', 'is_mandatory'],
  },
];

export const LIBRARY_COLUMNS: ColumnSpec[] = [
  {
    key: 'title',
    header: 'Titre *',
    required: true,
    format: 'Texte obligatoire',
    description: "Titre complet de l'ouvrage",
    example: 'EXEMPLE - Le Petit Prince',
    aliases: ['titre', 'title', 'ouvrage', 'livre'],
  },
  {
    key: 'isbn',
    header: 'ISBN',
    format: 'Texte / Code-barres',
    description: 'Identifiant ISBN (sert à éviter les doublons)',
    example: '9782070612758',
    aliases: ['isbn', 'code_isbn'],
  },
  {
    key: 'author',
    header: 'Auteur',
    format: 'Texte',
    description: "Nom de l'auteur principal",
    example: 'Antoine de Saint-Exupéry',
    aliases: ['auteur', 'author', 'ecrivain'],
  },
  {
    key: 'category_name',
    header: 'Catégorie',
    format: 'Texte (créée automatiquement si absente)',
    description: 'Rayon ou genre (ex: Roman, Sciences, Manuel)',
    example: 'Littérature',
    aliases: ['categorie', 'category_name', 'category', 'genre'],
  },
  {
    key: 'publisher',
    header: 'Éditeur',
    format: 'Texte',
    description: "Maison d'édition",
    example: 'Gallimard',
    aliases: ['editeur', 'publisher', 'maison_edition'],
  },
  {
    key: 'publication_year',
    header: 'Année publication',
    format: 'Nombre sur 4 chiffres',
    description: 'Année de parution',
    example: '1943',
    aliases: ['annee_publication', 'annee', 'publication_year'],
  },
  {
    key: 'language',
    header: 'Langue',
    format: 'Texte',
    description: "Langue principale de l'ouvrage",
    example: 'Français',
    aliases: ['langue', 'language'],
  },
  {
    key: 'edition',
    header: 'Édition',
    format: 'Texte',
    description: 'Numéro ou mention d’édition',
    example: 'Folio',
    aliases: ['edition'],
  },
  {
    key: 'pages',
    header: 'Pages',
    format: 'Entier positif',
    description: 'Nombre de pages',
    example: '96',
    aliases: ['pages', 'nb_pages'],
  },
  {
    key: 'shelf_location',
    header: 'Rayon / Emplacement',
    format: 'Texte',
    description: 'Cote ou étagère physique',
    example: 'Rayon A-2',
    aliases: ['rayon_emplacement', 'rayon', 'emplacement', 'shelf_location'],
  },
  {
    key: 'is_reference',
    header: 'Consultation sur place (Oui/Non)',
    format: 'Oui ou Non (Non par défaut)',
    description: 'Ouvrage exclu du prêt à domicile',
    example: 'Non',
    aliases: ['consultation_sur_place', 'reference', 'is_reference', 'sur_place'],
  },
  {
    key: 'copies_count',
    header: "Nombre d'exemplaires",
    format: 'Entier >= 0 (1 par défaut à la création)',
    description: 'Exemplaires créés automatiquement à la création',
    example: '3',
    aliases: ['nombre_d_exemplaires', 'exemplaires', 'copies_count', 'quantite'],
  },
  {
    key: 'description',
    header: 'Résumé / Notes',
    format: 'Texte libre',
    description: 'Description courte ou remarque',
    example: 'Classique jeunesse au programme',
    aliases: ['resume_notes', 'description', 'resume', 'notes'],
  },
];

export function getModuleColumns(moduleKey: ImportModuleKey): ColumnSpec[] {
  switch (moduleKey) {
    case 'staff':
      return STAFF_COLUMNS;
    case 'classes':
      return CLASSES_COLUMNS;
    case 'subjects':
      return SUBJECTS_COLUMNS;
    case 'students':
      return STUDENTS_COLUMNS;
    case 'fees':
      return FEES_COLUMNS;
    case 'library':
      return LIBRARY_COLUMNS;
  }
}

export function normalizeHeaderKey(raw: string): string {
  return raw
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/\([^)]*\)/g, ' ')
    .replace(/[*]/g, ' ')
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
}

function cleanText(raw: unknown): string {
  if (raw === null || raw === undefined) return '';
  return String(raw).trim();
}

function cleanOptional(raw: unknown): string | null {
  const txt = cleanText(raw);
  return txt.length > 0 ? txt : null;
}

export function parseExcelBoolean(raw: unknown, defaultValue = false): { value: boolean; valid: boolean } {
  if (raw === null || raw === undefined || String(raw).trim() === '') {
    return { value: defaultValue, valid: true };
  }
  if (typeof raw === 'boolean') {
    return { value: raw, valid: true };
  }
  if (typeof raw === 'number') {
    if (raw === 1) return { value: true, valid: true };
    if (raw === 0) return { value: false, valid: true };
    return { value: defaultValue, valid: false };
  }
  const normalized = String(raw)
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim()
    .toLowerCase();
  if (['oui', 'o', 'yes', 'y', 'true', 'vrai', '1'].includes(normalized)) {
    return { value: true, valid: true };
  }
  if (['non', 'n', 'no', 'false', 'faux', '0'].includes(normalized)) {
    return { value: false, valid: true };
  }
  return { value: defaultValue, valid: false };
}

export function parseExcelDate(raw: unknown): { value: string | null; valid: boolean } {
  if (raw === null || raw === undefined || String(raw).trim() === '') {
    return { value: null, valid: true };
  }
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    if (raw >= 1 && raw < 2958466) {
      const adjustedSerial = raw > 59 ? raw - 25569 : raw - 25568;
      const dt = new Date(Math.round(adjustedSerial * 86_400_000));
      const yNum = dt.getUTCFullYear();
      const mNum = dt.getUTCMonth() + 1;
      const dNum = dt.getUTCDate();
      if (isValidYmd(yNum, mNum, dNum)) {
        const y = String(yNum).padStart(4, '0');
        const m = String(mNum).padStart(2, '0');
        const d = String(dNum).padStart(2, '0');
        return { value: `${y}-${m}-${d}`, valid: true };
      }
    }
    return { value: null, valid: false };
  }
  const txt = String(raw).trim();
  const isoMatch = txt.match(/^(\d{4})-(\d{1,2})-(\d{1,2})$/);
  if (isoMatch) {
    const [, y, m, d] = isoMatch;
    if (isValidYmd(Number(y), Number(m), Number(d))) {
      return { value: `${y}-${m.padStart(2, '0')}-${d.padStart(2, '0')}`, valid: true };
    }
    return { value: null, valid: false };
  }
  const frMatch = txt.match(/^(\d{1,2})[/\-.](\d{1,2})[/\-.](\d{4})$/);
  if (frMatch) {
    const [, d, m, y] = frMatch;
    if (isValidYmd(Number(y), Number(m), Number(d))) {
      return { value: `${y}-${m.padStart(2, '0')}-${d.padStart(2, '0')}`, valid: true };
    }
    return { value: null, valid: false };
  }
  return { value: null, valid: false };
}

function isValidYmd(y: number, m: number, d: number): boolean {
  if (y < 1900 || y > 2100 || m < 1 || m > 12 || d < 1 || d > 31) return false;
  const dt = new Date(Date.UTC(y, m - 1, d));
  return dt.getUTCFullYear() === y && dt.getUTCMonth() === m - 1 && dt.getUTCDate() === d;
}

export function normalizeSexe(raw: unknown): { value: string | null; valid: boolean } {
  const txt = cleanText(raw);
  if (!txt) return { value: null, valid: true };
  const norm = txt.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
  if (['m', 'masculin', 'homme', 'h', 'garcon'].includes(norm)) return { value: 'M', valid: true };
  if (['f', 'feminin', 'femme', 'fille'].includes(norm)) return { value: 'F', valid: true };
  return { value: null, valid: false };
}

function parseOptionalInt(raw: unknown): { value: number | null; valid: boolean } {
  const txt = cleanText(raw);
  if (!txt) return { value: null, valid: true };
  const num = Number(txt.replace(',', '.'));
  if (!Number.isInteger(num) || num < 0) return { value: null, valid: false };
  return { value: num, valid: true };
}

function parseOptionalFloat(raw: unknown): { value: number | null; valid: boolean } {
  const txt = cleanText(raw);
  if (!txt) return { value: null, valid: true };
  const num = Number(txt.replace(',', '.'));
  if (!Number.isFinite(num) || num < 0) return { value: null, valid: false };
  return { value: num, valid: true };
}

function buildStyledSheet(headers: string[], rows: (string | number | boolean | null | undefined)[][]): XLSX.WorkSheet {
  const data = [headers, ...rows.map((r) => r.map((c) => c ?? ''))];
  const ws = XLSX.utils.aoa_to_sheet(data);
  ws['!cols'] = headers.map((h, i) => {
    let w = h.length;
    for (let r = 0; r < rows.length && r < 250; r++) {
      const len = String(rows[r][i] ?? '').length;
      if (len > w) w = len;
    }
    return { wch: Math.min(Math.max(w + 3, 14), 42) };
  });
  return ws;
}

export function workbookToBase64(wb: XLSX.WorkBook): string {
  return XLSX.write(wb, { type: 'base64', bookType: 'xlsx' }) as string;
}

function buildGuideRows(specs: ColumnSpec[], refs?: StructureReferences): (string | number)[][] {
  const rows: (string | number)[][] = [
    ['GUIDE DE REMPLISSAGE', '', '', ''],
    ['Colonne Excel', 'Obligatoire', 'Format / Valeurs autorisées', 'Explication'],
    ...specs.map((c) => [c.header, c.required ? 'OUI' : 'Non', c.format, c.description]),
    ['', '', '', ''],
    ['NOTE IMPORTANTE', 'Les lignes commençant par "EXEMPLE -" sont automatiquement ignorées à l’import.', '', ''],
  ];

  if (refs?.sections && refs.sections.length > 0) {
    rows.push(['', '', '', '']);
    rows.push(['SECTIONS EXISTANTES', refs.sections.map((s) => s.name).join(' | '), '', '']);
  }
  if (refs?.levels && refs.levels.length > 0) {
    rows.push(['NIVEAUX EXISTANTS', refs.levels.map((l) => l.name).join(' | '), '', '']);
  }
  if (refs?.series && refs.series.length > 0) {
    rows.push(['SÉRIES EXISTANTES', refs.series.map((s) => s.name).join(' | '), '', '']);
  }
  if (refs?.classes && refs.classes.length > 0) {
    rows.push(['', '', '', '']);
    rows.push(['CLASSES EXISTANTES (Année sélectionnée)', refs.classes.map((c) => c.name).join(' | '), '', '']);
  }
  if (refs?.libraryCategories && refs.libraryCategories.length > 0) {
    rows.push(['', '', '', '']);
    rows.push(['CATÉGORIES BIBLIOTHÈQUE', refs.libraryCategories.map((c) => c.name).join(' | '), '', '']);
  }
  if (refs?.staff && refs.staff.length > 0) {
    rows.push(['', '', '', '']);
    rows.push(['PERSONNEL DISPONIBLE (Pour colonne Professeur / Titulaire)', 'Matricule', 'Email', 'Nom & Prénoms']);
    refs.staff.slice(0, 200).forEach((st) => {
      rows.push(['', st.matricule || '', st.email || '', `${st.nom} ${st.prenoms}`.trim()]);
    });
  }
  return rows;
}

export function buildTemplateWorkbookBase64(moduleKey: ImportModuleKey, refs?: StructureReferences): string {
  const wb = XLSX.utils.book_new();
  const specs = getModuleColumns(moduleKey);
  const headers = specs.map((c) => c.header);
  const sampleRow = specs.map((c) => c.example);

  const dataSheet = buildStyledSheet(headers, [sampleRow]);
  XLSX.utils.book_append_sheet(wb, dataSheet, 'Données');

  const guideSheet = buildStyledSheet(['Rubrique', 'Paramètre / Code', 'Détail', 'Note'], buildGuideRows(specs, refs).slice(1));
  XLSX.utils.book_append_sheet(wb, guideSheet, 'Guide & Valeurs');

  return workbookToBase64(wb);
}

export function buildStaffExportBase64(staffList: Array<Record<string, any>>): string {
  const wb = XLSX.utils.book_new();
  const headers = STAFF_COLUMNS.map((c) => c.header);
  const rows = staffList.map((item) =>
    STAFF_COLUMNS.map((spec) => {
      const val = item[spec.key];
      if (typeof val === 'boolean') return val ? 'Oui' : 'Non';
      return val ?? '';
    }),
  );
  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

export function buildClassesExportBase64(
  classes: ExistingClassSummary[],
  refs?: StructureReferences,
): string {
  const wb = XLSX.utils.book_new();
  const headers = CLASSES_COLUMNS.map((c) => c.header);
  const sectionsById = new Map((refs?.sections ?? []).map((s) => [s.id, s.name]));
  const levelsById = new Map((refs?.levels ?? []).map((l) => [l.id, l]));
  const seriesById = new Map((refs?.series ?? []).map((s) => [s.id, s.name]));
  const staffById = new Map((refs?.staff ?? []).map((s) => [s.id, s]));

  const rows = classes.map((cls) => {
    const levelObj = cls.level_id ? levelsById.get(cls.level_id) : undefined;
    const sectionName = levelObj ? (sectionsById.get(levelObj.section_id) ?? '') : '';
    const levelName = levelObj?.name || cls.level || '';
    const seriesName = cls.series_id ? (seriesById.get(cls.series_id) ?? '') : '';
    const teacher = cls.homeroom_teacher_id ? staffById.get(cls.homeroom_teacher_id) : undefined;
    const teacherRef = teacher
      ? (teacher.matricule || teacher.email || `${teacher.nom} ${teacher.prenoms}`.trim())
      : '';
    return [cls.name, sectionName, levelName, seriesName, teacherRef];
  });

  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

export function buildSubjectsExportBase64(
  classSubjects: ExistingSubjectClassSummary[],
  refs?: StructureReferences,
): string {
  const wb = XLSX.utils.book_new();
  const headers = SUBJECTS_COLUMNS.map((c) => c.header);
  const staffById = new Map((refs?.staff ?? []).map((s) => [s.id, s]));

  const rows = classSubjects.map((cs) => {
    const teacher = cs.teacher_id ? staffById.get(cs.teacher_id) : undefined;
    const teacherRef = teacher
      ? (teacher.matricule || teacher.email || `${teacher.nom} ${teacher.prenoms}`.trim())
      : '';
    return [
      cs.subject_name ?? '',
      cs.subject_code ?? '',
      cs.class_name ?? '',
      cs.coefficient,
      cs.weekly_hours ?? '',
      cs.subject_type ?? '',
      cs.is_mandatory === false ? 'Non' : 'Oui',
      teacherRef,
      '',
    ];
  });

  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

export function buildStudentsExportBase64(students: ExistingStudentSummary[]): string {
  const wb = XLSX.utils.book_new();
  const headers = STUDENTS_COLUMNS.map((c) => c.header);

  const rows = students.map((st) => [
    st.matricule ?? '',
    st.last_name ?? '',
    st.first_name ?? '',
    st.gender ?? '',
    st.birth_date ?? '',
    st.birth_place ?? '',
    st.class_name ?? '',
    st.enrollment_type ?? 'NEW',
    st.address ?? '',
    st.phone ?? '',
    st.parent_name ?? '',
    st.parent_phone ?? '',
    st.parent_email ?? '',
    st.blood_type ?? '',
    st.medical_notes ?? '',
  ]);

  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

export function buildFeesExportBase64(fees: ExistingFeeSummary[]): string {
  const wb = XLSX.utils.book_new();
  const headers = FEES_COLUMNS.map((c) => c.header);

  const rows = fees.map((f) => [
    f.name,
    f.amount,
    f.fee_type ?? 'SCOLARITE',
    f.applies_to ?? 'ALL',
    f.class_name ?? '',
    f.level ?? '',
    f.due_date ?? '',
    f.is_mandatory === false ? 'Non' : 'Oui',
  ]);

  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

export function buildLibraryExportBase64(books: ExistingLibraryBookSummary[]): string {
  const wb = XLSX.utils.book_new();
  const headers = LIBRARY_COLUMNS.map((c) => c.header);

  const rows = books.map((b) => [
    b.title,
    b.isbn ?? '',
    b.author ?? '',
    b.category_name ?? '',
    b.publisher ?? '',
    b.publication_year ?? '',
    b.language ?? '',
    b.edition ?? '',
    b.pages ?? '',
    b.shelf_location ?? '',
    b.is_reference ? 'Oui' : 'Non',
    b.copy_count ?? 0,
    b.description ?? '',
  ]);

  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Données');
  return workbookToBase64(wb);
}

function buildAliasMap(specs: ColumnSpec[]): Map<string, string> {
  const map = new Map<string, string>();
  for (const spec of specs) {
    map.set(normalizeHeaderKey(spec.header), spec.key);
    map.set(normalizeHeaderKey(spec.key), spec.key);
    for (const alias of spec.aliases) {
      map.set(normalizeHeaderKey(alias), spec.key);
    }
  }
  return map;
}

export function extractSheetRows(buffer: ArrayBuffer, specs: ColumnSpec[]): Array<{ rowNumber: number; values: Record<string, unknown>; rawDisplay: Record<string, string> }> {
  const wb = XLSX.read(buffer, { type: 'array', cellDates: false });
  const preferredName =
    wb.SheetNames.find((n) => normalizeHeaderKey(n) === 'donnees') ||
    wb.SheetNames.find((n) => !normalizeHeaderKey(n).includes('guide')) ||
    wb.SheetNames[0];
  if (!preferredName) return [];

  const ws = wb.Sheets[preferredName];
  const matrix = XLSX.utils.sheet_to_json<unknown[]>(ws, { header: 1, raw: true, defval: '' });
  const formattedMatrix = XLSX.utils.sheet_to_json<unknown[]>(ws, { header: 1, raw: false, defval: '' });

  if (matrix.length < 2) return [];

  const headerRow = (matrix[0] || []).map((h) => String(h ?? ''));
  const aliasMap = buildAliasMap(specs);
  const colToField = new Map<number, string>();
  headerRow.forEach((h, idx) => {
    const mapped = aliasMap.get(normalizeHeaderKey(h));
    if (mapped) colToField.set(idx, mapped);
  });

  const result: Array<{ rowNumber: number; values: Record<string, unknown>; rawDisplay: Record<string, string> }> = [];
  for (let r = 1; r < matrix.length; r++) {
    const row = matrix[r] || [];
    const dispRow = formattedMatrix[r] || [];
    const hasAnyValue = row.some((cell) => cleanText(cell) !== '');
    if (!hasAnyValue) continue;

    const values: Record<string, unknown> = {};
    const rawDisplay: Record<string, string> = {};
    colToField.forEach((field, colIdx) => {
      const rawVal = row[colIdx];
      const dispVal = cleanText(dispRow[colIdx]);
      // Préserver la représentation texte formatée pour téléphones/matricules/codes afin de ne jamais perdre les zéros initiaux
      if ([
        'matricule',
        'telephone_principal',
        'telephone_secondaire',
        'homeroom_teacher_ref',
        'phone',
        'parent_phone',
        'teacher_ref',
        'subject_code',
        'isbn',
      ].includes(field)) {
        values[field] = dispVal || cleanText(rawVal);
      } else {
        values[field] = rawVal;
      }
      rawDisplay[field] = dispVal || cleanText(rawVal);
    });

    // Ignorer la ligne d'exemple fournie dans le modèle
    const primaryExampleCheck = `${cleanText(values.matricule)} ${cleanText(values.nom)} ${cleanText(values.name)} ${cleanText(values.last_name)} ${cleanText(values.subject_name)} ${cleanText(values.title)}`.trim();
    if (
      /^EXEMPLE\s*-/i.test(cleanText(values.nom)) ||
      /^EXEMPLE\s*-/i.test(cleanText(values.name)) ||
      /^EXEMPLE\s*-/i.test(cleanText(values.last_name)) ||
      /^EXEMPLE\s*-/i.test(cleanText(values.subject_name)) ||
      /^EXEMPLE\s*-/i.test(cleanText(values.title)) ||
      /^EXEMPLE\s*-/i.test(primaryExampleCheck)
    ) {
      continue;
    }

    result.push({
      rowNumber: r + 1,
      values,
      rawDisplay,
    });
  }
  return result;
}

export function validateStaffImportRows(
  buffer: ArrayBuffer,
  existingStaff: ExistingStaffSummary[],
): PreviewEntry<StaffImportRow>[] {
  const parsed = extractSheetRows(buffer, STAFF_COLUMNS);
  const seenMatricules = new Set<string>();
  const seenEmails = new Set<string>();
  const existingByMatricule = new Map<string, ExistingStaffSummary>();
  const existingByEmail = new Map<string, ExistingStaffSummary>();
  const existingByName = new Map<string, ExistingStaffSummary>();

  for (const s of existingStaff) {
    if (s.matricule) existingByMatricule.set(s.matricule.trim().toLowerCase(), s);
    if (s.email) existingByEmail.set(s.email.trim().toLowerCase(), s);
    existingByName.set(`${s.nom.trim().toLowerCase()}|${s.prenoms.trim().toLowerCase()}`, s);
  }

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const nom = cleanText(values.nom);
    const prenoms = cleanText(values.prenoms);
    if (!nom) errors.push('Nom obligatoire manquant');
    if (!prenoms) errors.push('Prénoms obligatoires manquants');

    const matricule = cleanOptional(values.matricule);
    if (matricule) {
      const mKey = matricule.toLowerCase();
      if (seenMatricules.has(mKey)) errors.push(`Matricule en double dans le fichier (${matricule})`);
      seenMatricules.add(mKey);
    }

    const email = cleanOptional(values.email);
    if (email) {
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) errors.push(`Email invalide (${email})`);
      const eKey = email.toLowerCase();
      if (seenEmails.has(eKey)) errors.push(`Email en double dans le fichier (${email})`);
      seenEmails.add(eKey);
    }

    const sexeParsed = normalizeSexe(values.sexe);
    if (!sexeParsed.valid) errors.push(`Sexe invalide (${cleanText(values.sexe)}), attendu M ou F`);

    const birthParsed = parseExcelDate(values.date_naissance);
    if (!birthParsed.valid) errors.push(`Date de naissance invalide (${cleanText(values.date_naissance)})`);

    const recruitParsed = parseExcelDate(values.date_recrutement);
    if (!recruitParsed.valid) errors.push(`Date de recrutement invalide (${cleanText(values.date_recrutement)})`);

    const enfantsParsed = parseOptionalInt(values.nombre_enfants);
    if (!enfantsParsed.valid) errors.push("Nombre d'enfants invalide");

    const volParsed = parseOptionalFloat(values.volume_horaire_hebdo);
    if (!volParsed.valid) errors.push('Volume horaire hebdo invalide');

    const profPrincParsed = parseExcelBoolean(values.est_prof_principal, false);
    if (!profPrincParsed.valid) errors.push('Prof principal invalide (Oui/Non)');

    const respParsed = parseExcelBoolean(values.est_responsable_classe, false);
    if (!respParsed.valid) errors.push('Responsable classe invalide (Oui/Non)');

    const actifParsed = parseExcelBoolean(values.est_actif, true);
    if (!actifParsed.valid) errors.push('Actif invalide (Oui/Non)');

    const existing =
      (matricule && existingByMatricule.get(matricule.toLowerCase())) ||
      (email && existingByEmail.get(email.toLowerCase())) ||
      (nom && prenoms && existingByName.get(`${nom.toLowerCase()}|${prenoms.toLowerCase()}`)) ||
      undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing ? `${existing.nom} ${existing.prenoms}` : undefined,
      data: {
        row_number: rowNumber,
        matricule,
        nom,
        prenoms,
        sexe: sexeParsed.value,
        date_naissance: birthParsed.value,
        lieu_naissance: cleanOptional(values.lieu_naissance),
        nationalite: cleanOptional(values.nationalite),
        situation_matrimoniale: cleanOptional(values.situation_matrimoniale),
        nombre_enfants: enfantsParsed.value,
        telephone_principal: cleanOptional(values.telephone_principal),
        telephone_secondaire: cleanOptional(values.telephone_secondaire),
        email,
        adresse: cleanOptional(values.adresse),
        type_personnel: cleanOptional(values.type_personnel),
        fonction: cleanOptional(values.fonction),
        statut_professionnel: cleanOptional(values.statut_professionnel),
        categorie: cleanOptional(values.categorie),
        grade: cleanOptional(values.grade),
        diplome_academique: cleanOptional(values.diplome_academique),
        diplome_professionnel: cleanOptional(values.diplome_professionnel),
        specialite: cleanOptional(values.specialite),
        date_recrutement: recruitParsed.value,
        matiere_principale: cleanOptional(values.matiere_principale),
        volume_horaire_hebdo: volParsed.value,
        est_prof_principal: profPrincParsed.value,
        est_responsable_classe: respParsed.value,
        statut_administratif: cleanOptional(values.statut_administratif) || 'Actif',
        est_actif: actifParsed.value,
        observations: cleanOptional(values.observations),
      },
    };
  });
}

export function validateClassImportRows(
  buffer: ArrayBuffer,
  existingClasses: ExistingClassSummary[],
  existingStaff: ExistingStaffSummary[],
): PreviewEntry<ClassImportRow>[] {
  const parsed = extractSheetRows(buffer, CLASSES_COLUMNS);
  const seenNames = new Set<string>();
  const existingByName = new Map(existingClasses.map((c) => [c.name.trim().toLowerCase(), c]));

  const staffLookup = new Set<string>();
  for (const s of existingStaff) {
    if (s.matricule) staffLookup.add(s.matricule.trim().toLowerCase());
    if (s.email) staffLookup.add(s.email.trim().toLowerCase());
    staffLookup.add(`${s.nom.trim().toLowerCase()} ${s.prenoms.trim().toLowerCase()}`.trim());
    staffLookup.add(`${s.prenoms.trim().toLowerCase()} ${s.nom.trim().toLowerCase()}`.trim());
  }

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const name = cleanText(values.name);
    if (!name) {
      errors.push('Nom de classe obligatoire manquant');
    } else {
      const nKey = name.toLowerCase();
      if (seenNames.has(nKey)) errors.push(`Classe en double dans le fichier (${name})`);
      seenNames.add(nKey);
    }

    const sectionName = cleanOptional(values.section_name);
    const levelName = cleanOptional(values.level_name);
    const seriesName = cleanOptional(values.series_name);
    if (seriesName && !levelName) {
      errors.push('Une série nécessite un niveau renseigné');
    }

    const teacherRef = cleanOptional(values.homeroom_teacher_ref);
    if (teacherRef && existingStaff.length > 0 && !staffLookup.has(teacherRef.toLowerCase())) {
      errors.push(`Professeur titulaire introuvable (${teacherRef})`);
    } else if (teacherRef && existingStaff.length === 0) {
      errors.push(`Aucun personnel enregistré pour associer "${teacherRef}" (importez d'abord le Personnel)`);
    }

    const existing = name ? existingByName.get(name.toLowerCase()) : undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing?.name,
      data: {
        row_number: rowNumber,
        name,
        section_name: sectionName,
        level_name: levelName,
        series_name: seriesName,
        homeroom_teacher_ref: teacherRef,
      },
    };
  });
}

function normalizeEnrollmentType(raw: unknown): { value: string; valid: boolean } {
  const txt = cleanText(raw);
  if (!txt) return { value: 'NEW', valid: true };
  const norm = txt.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase();
  if (['NEW', 'NOUVEAU', 'NOUVELLE'].includes(norm)) return { value: 'NEW', valid: true };
  if (['REPEAT', 'REDOUBLANT', 'REDOUBLANTE'].includes(norm)) return { value: 'REPEAT', valid: true };
  if (['TRANSFER', 'TRANSFERT', 'TRANSFERE'].includes(norm)) return { value: 'TRANSFER', valid: true };
  return { value: 'NEW', valid: false };
}

function buildStaffLookupSet(existingStaff: ExistingStaffSummary[]): Set<string> {
  const staffLookup = new Set<string>();
  for (const s of existingStaff) {
    if (s.matricule) staffLookup.add(s.matricule.trim().toLowerCase());
    if (s.email) staffLookup.add(s.email.trim().toLowerCase());
    staffLookup.add(`${s.nom.trim().toLowerCase()} ${s.prenoms.trim().toLowerCase()}`.trim());
    staffLookup.add(`${s.prenoms.trim().toLowerCase()} ${s.nom.trim().toLowerCase()}`.trim());
  }
  return staffLookup;
}

export function validateSubjectImportRows(
  buffer: ArrayBuffer,
  existingClasses: ExistingClassSummary[],
  existingClassSubjects: ExistingSubjectClassSummary[],
  existingStaff: ExistingStaffSummary[],
): PreviewEntry<SubjectImportRow>[] {
  const parsed = extractSheetRows(buffer, SUBJECTS_COLUMNS);
  const seenPairs = new Set<string>();
  const classesByName = new Map(existingClasses.map((c) => [c.name.trim().toLowerCase(), c]));
  const existingPairs = new Map(
    existingClassSubjects
      .filter((cs) => cs.class_name && cs.subject_name)
      .map((cs) => [`${cs.class_name!.trim().toLowerCase()}|${cs.subject_name!.trim().toLowerCase()}`, cs]),
  );
  const staffLookup = buildStaffLookupSet(existingStaff);

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const subjectName = cleanText(values.subject_name);
    const className = cleanText(values.class_name);
    if (!subjectName) errors.push('Nom de matière obligatoire manquant');
    if (!className) errors.push('Nom de classe obligatoire manquant');

    if (className && !classesByName.has(className.toLowerCase())) {
      errors.push(`Classe introuvable pour cette année (${className})`);
    }

    if (subjectName && className) {
      const pairKey = `${className.toLowerCase()}|${subjectName.toLowerCase()}`;
      if (seenPairs.has(pairKey)) {
        errors.push(`Doublon dans le fichier (${subjectName} dans ${className})`);
      }
      seenPairs.add(pairKey);
    }

    const coefRaw = cleanText(values.coefficient);
    let coefficient = 1;
    if (!coefRaw) {
      errors.push('Coefficient obligatoire manquant');
    } else {
      const num = Number(coefRaw.replace(',', '.'));
      if (!Number.isFinite(num) || num <= 0) {
        errors.push(`Coefficient invalide (${coefRaw}), doit être > 0`);
      } else {
        coefficient = num;
      }
    }

    const hoursParsed = parseOptionalFloat(values.weekly_hours);
    if (!hoursParsed.valid) errors.push('Heures / semaine invalides');

    const mandatoryParsed = parseExcelBoolean(values.is_mandatory, true);
    if (!mandatoryParsed.valid) errors.push('Obligatoire invalide (Oui/Non)');

    const teacherRef = cleanOptional(values.teacher_ref);
    if (teacherRef && existingStaff.length > 0 && !staffLookup.has(teacherRef.toLowerCase())) {
      errors.push(`Professeur introuvable (${teacherRef})`);
    } else if (teacherRef && existingStaff.length === 0) {
      errors.push(`Aucun personnel enregistré pour associer "${teacherRef}"`);
    }

    const existing =
      className && subjectName
        ? existingPairs.get(`${className.toLowerCase()}|${subjectName.toLowerCase()}`)
        : undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing ? `${existing.subject_name} · ${existing.class_name}` : undefined,
      data: {
        row_number: rowNumber,
        subject_name: subjectName,
        subject_code: cleanOptional(values.subject_code),
        class_name: className,
        coefficient,
        weekly_hours: hoursParsed.value,
        subject_type: cleanOptional(values.subject_type),
        is_mandatory: mandatoryParsed.value,
        teacher_ref: teacherRef,
        color: cleanOptional(values.color),
      },
    };
  });
}

export function validateStudentImportRows(
  buffer: ArrayBuffer,
  existingStudents: ExistingStudentSummary[],
  existingClasses: ExistingClassSummary[],
): PreviewEntry<StudentImportRow>[] {
  const parsed = extractSheetRows(buffer, STUDENTS_COLUMNS);
  const seenMatricules = new Set<string>();
  const seenNames = new Set<string>();
  const classesByName = new Map(existingClasses.map((c) => [c.name.trim().toLowerCase(), c]));

  const existingByMatricule = new Map<string, ExistingStudentSummary>();
  const existingByNameBirth = new Map<string, ExistingStudentSummary>();
  for (const st of existingStudents) {
    if (st.matricule) existingByMatricule.set(st.matricule.trim().toLowerCase(), st);
    const fullKey = `${(st.last_name ?? '').trim().toLowerCase()}|${(st.first_name ?? '').trim().toLowerCase()}|${(st.birth_date ?? '').trim()}`;
    existingByNameBirth.set(fullKey, st);
  }

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const lastName = cleanText(values.last_name);
    const firstName = cleanText(values.first_name);
    const className = cleanText(values.class_name);

    if (!lastName) errors.push('Nom obligatoire manquant');
    if (!firstName) errors.push('Prénoms obligatoires manquants');
    if (!className) {
      errors.push('Classe obligatoire manquante');
    } else if (!classesByName.has(className.toLowerCase())) {
      errors.push(`Classe introuvable pour cette année (${className})`);
    }

    const matricule = cleanOptional(values.matricule);
    if (matricule) {
      const mKey = matricule.toLowerCase();
      if (seenMatricules.has(mKey)) errors.push(`Matricule en double dans le fichier (${matricule})`);
      seenMatricules.add(mKey);
    }

    const genderParsed = normalizeSexe(values.gender);
    if (!genderParsed.valid) errors.push(`Sexe invalide (${cleanText(values.gender)}), attendu M ou F`);

    const birthParsed = parseExcelDate(values.birth_date);
    if (!birthParsed.valid) errors.push(`Date de naissance invalide (${cleanText(values.birth_date)})`);

    const enrollmentTypeParsed = normalizeEnrollmentType(values.enrollment_type);
    if (!enrollmentTypeParsed.valid) {
      errors.push(`Type d'inscription invalide (${cleanText(values.enrollment_type)})`);
    }

    const parentEmail = cleanOptional(values.parent_email);
    if (parentEmail && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(parentEmail)) {
      errors.push(`Email parent invalide (${parentEmail})`);
    }

    if (lastName && firstName) {
      const nameKey = `${lastName.toLowerCase()}|${firstName.toLowerCase()}|${birthParsed.value ?? ''}`;
      if (seenNames.has(nameKey)) {
        errors.push(`Élève potentiellement en double dans le fichier (${lastName} ${firstName})`);
      }
      seenNames.add(nameKey);
    }

    const existing =
      (matricule && existingByMatricule.get(matricule.toLowerCase())) ||
      (lastName &&
        firstName &&
        existingByNameBirth.get(
          `${lastName.toLowerCase()}|${firstName.toLowerCase()}|${birthParsed.value ?? ''}`,
        )) ||
      undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing ? `${existing.last_name ?? ''} ${existing.first_name ?? ''}`.trim() : undefined,
      data: {
        row_number: rowNumber,
        matricule,
        last_name: lastName,
        first_name: firstName,
        gender: genderParsed.value,
        birth_date: birthParsed.value,
        birth_place: cleanOptional(values.birth_place),
        class_name: className,
        enrollment_type: enrollmentTypeParsed.value,
        address: cleanOptional(values.address),
        phone: cleanOptional(values.phone),
        parent_name: cleanOptional(values.parent_name),
        parent_phone: cleanOptional(values.parent_phone),
        parent_email: parentEmail,
        blood_type: cleanOptional(values.blood_type),
        medical_notes: cleanOptional(values.medical_notes),
      },
    };
  });
}

function normalizeFeeType(raw: unknown): string {
  const txt = cleanText(raw);
  if (!txt) return 'SCOLARITE';
  return txt.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase();
}

function normalizeAppliesTo(raw: unknown): { value: 'ALL' | 'CLASS' | 'LEVEL'; valid: boolean } {
  const txt = cleanText(raw);
  if (!txt) return { value: 'ALL', valid: true };
  const norm = txt.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase();
  if (['ALL', 'TOUS', 'TOUT', 'ECOLE', 'GENERAL'].includes(norm)) return { value: 'ALL', valid: true };
  if (['CLASS', 'CLASSE'].includes(norm)) return { value: 'CLASS', valid: true };
  if (['LEVEL', 'NIVEAU'].includes(norm)) return { value: 'LEVEL', valid: true };
  return { value: 'ALL', valid: false };
}

export function validateFeeImportRows(
  buffer: ArrayBuffer,
  existingFees: ExistingFeeSummary[],
  existingClasses: ExistingClassSummary[],
): PreviewEntry<FeeImportRow>[] {
  const parsed = extractSheetRows(buffer, FEES_COLUMNS);
  const seenKeys = new Set<string>();
  const classesByName = new Map(existingClasses.map((c) => [c.name.trim().toLowerCase(), c]));
  const existingByKey = new Map<string, ExistingFeeSummary>();
  for (const f of existingFees) {
    const scopeTarget =
      f.applies_to === 'CLASS'
        ? (f.class_name ?? '').trim().toLowerCase()
        : f.applies_to === 'LEVEL'
          ? (f.level ?? '').trim().toLowerCase()
          : '';
    existingByKey.set(
      `${f.name.trim().toLowerCase()}|${f.applies_to}|${scopeTarget}`,
      f,
    );
  }

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const name = cleanText(values.name);
    if (!name) errors.push('Libellé obligatoire manquant');

    const amountParsed = parseOptionalInt(values.amount);
    let amount = 0;
    if (!cleanText(values.amount)) {
      errors.push('Montant obligatoire manquant');
    } else if (!amountParsed.valid || amountParsed.value === null || amountParsed.value <= 0) {
      errors.push(`Montant invalide (${cleanText(values.amount)}), entier > 0 attendu`);
    } else {
      amount = amountParsed.value;
    }

    const scopeParsed = normalizeAppliesTo(values.applies_to);
    if (!scopeParsed.valid) {
      errors.push(`Portée invalide (${cleanText(values.applies_to)}), attendu ALL, CLASS ou LEVEL`);
    }

    let className = cleanOptional(values.class_name);
    let level = cleanOptional(values.level);
    if (scopeParsed.value === 'CLASS') {
      if (!className) {
        errors.push('Classe obligatoire lorsque Portée = CLASS');
      } else if (!classesByName.has(className.toLowerCase())) {
        errors.push(`Classe introuvable pour cette année (${className})`);
      }
      level = null;
    } else if (scopeParsed.value === 'LEVEL') {
      if (!level) errors.push('Niveau obligatoire lorsque Portée = LEVEL');
      className = null;
    } else {
      className = null;
      level = null;
    }

    const dueParsed = parseExcelDate(values.due_date);
    if (!dueParsed.valid) errors.push(`Date d'échéance invalide (${cleanText(values.due_date)})`);

    const mandatoryParsed = parseExcelBoolean(values.is_mandatory, true);
    if (!mandatoryParsed.valid) errors.push('Obligatoire invalide (Oui/Non)');

    const scopeKey =
      scopeParsed.value === 'CLASS'
        ? (className ?? '').toLowerCase()
        : scopeParsed.value === 'LEVEL'
          ? (level ?? '').toLowerCase()
          : '';
    const fullKey = `${name.toLowerCase()}|${scopeParsed.value}|${scopeKey}`;
    if (name) {
      if (seenKeys.has(fullKey)) errors.push(`Tarif en double dans le fichier (${name})`);
      seenKeys.add(fullKey);
    }

    const existing = name ? existingByKey.get(fullKey) : undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing?.name,
      data: {
        row_number: rowNumber,
        name,
        amount,
        fee_type: normalizeFeeType(values.fee_type),
        applies_to: scopeParsed.value,
        class_name: className,
        level,
        due_date: dueParsed.value,
        is_mandatory: mandatoryParsed.value,
      },
    };
  });
}

export function validateLibraryImportRows(
  buffer: ArrayBuffer,
  existingBooks: ExistingLibraryBookSummary[],
): PreviewEntry<LibraryBookImportRow>[] {
  const parsed = extractSheetRows(buffer, LIBRARY_COLUMNS);
  const seenIsbn = new Set<string>();
  const seenTitleAuthor = new Set<string>();

  const existingByIsbn = new Map<string, ExistingLibraryBookSummary>();
  const existingByTitleAuthor = new Map<string, ExistingLibraryBookSummary>();
  for (const b of existingBooks) {
    if (b.isbn) existingByIsbn.set(b.isbn.trim().toLowerCase(), b);
    existingByTitleAuthor.set(
      `${b.title.trim().toLowerCase()}|${(b.author ?? '').trim().toLowerCase()}`,
      b,
    );
  }

  return parsed.map(({ rowNumber, values, rawDisplay }) => {
    const errors: string[] = [];
    const title = cleanText(values.title);
    if (!title) errors.push('Titre obligatoire manquant');

    const isbn = cleanOptional(values.isbn);
    const author = cleanOptional(values.author);

    if (isbn) {
      const k = isbn.toLowerCase();
      if (seenIsbn.has(k)) errors.push(`ISBN en double dans le fichier (${isbn})`);
      seenIsbn.add(k);
    }
    if (title) {
      const k = `${title.toLowerCase()}|${(author ?? '').toLowerCase()}`;
      if (seenTitleAuthor.has(k)) errors.push(`Ouvrage en double dans le fichier (${title})`);
      seenTitleAuthor.add(k);
    }

    const yearParsed = parseOptionalInt(values.publication_year);
    if (
      !yearParsed.valid ||
      (yearParsed.value !== null && (yearParsed.value < 1000 || yearParsed.value > 2100))
    ) {
      errors.push(`Année de publication invalide (${cleanText(values.publication_year)})`);
    }

    const pagesParsed = parseOptionalInt(values.pages);
    if (!pagesParsed.valid || pagesParsed.value === 0) {
      errors.push('Nombre de pages invalide');
    }

    const refParsed = parseExcelBoolean(values.is_reference, false);
    if (!refParsed.valid) errors.push('Consultation sur place invalide (Oui/Non)');

    const copiesParsed = parseOptionalInt(values.copies_count);
    let copiesCount = 1;
    if (!copiesParsed.valid) {
      errors.push("Nombre d'exemplaires invalide");
    } else if (copiesParsed.value !== null) {
      copiesCount = copiesParsed.value;
    }

    const existing =
      (isbn && existingByIsbn.get(isbn.toLowerCase())) ||
      (title && existingByTitleAuthor.get(`${title.toLowerCase()}|${(author ?? '').toLowerCase()}`)) ||
      undefined;

    return {
      rowNumber,
      status: errors.length > 0 ? 'error' : existing ? 'update' : 'create',
      errors,
      raw: rawDisplay,
      matchHint: existing?.title,
      data: {
        row_number: rowNumber,
        title,
        isbn,
        author,
        category_name: cleanOptional(values.category_name),
        publisher: cleanOptional(values.publisher),
        publication_year: yearParsed.value,
        language: cleanOptional(values.language),
        edition: cleanOptional(values.edition),
        pages: pagesParsed.value,
        shelf_location: cleanOptional(values.shelf_location),
        is_reference: refParsed.value,
        copies_count: copiesCount,
        description: cleanOptional(values.description),
      },
    };
  });
}

export function buildErrorReportBase64(
  moduleKey: ImportModuleKey,
  entries: Array<{ rowNumber: number; errors: string[]; raw: Record<string, string> }>,
): string {
  const wb = XLSX.utils.book_new();
  const specs = getModuleColumns(moduleKey);
  const headers = ['Ligne', ...specs.map((c) => c.header), 'Motif_Erreur'];
  const rows = entries.map((e) => [
    e.rowNumber,
    ...specs.map((c) => e.raw[c.key] ?? ''),
    e.errors.join(' ; '),
  ]);
  XLSX.utils.book_append_sheet(wb, buildStyledSheet(headers, rows), 'Lignes en erreur');
  return workbookToBase64(wb);
}
