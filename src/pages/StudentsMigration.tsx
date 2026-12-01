import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useAuth } from '../contexts/AuthContext';
import { useYear } from '../contexts/YearContext';
import StudentProfileModal from '../components/StudentProfileModal';
import BulkMigrationModal from '../components/BulkMigrationModal';
import {
  Search, UserPlus, Pencil, Trash2, Users, Eye,
  GraduationCap, BookOpen, ArrowRight, ArrowRightLeft,
  GraduationCap as RepeatIcon, X, Check, AlertCircle
} from 'lucide-react';
import { LevelDropdown, AnimatedSelect } from '../components/ui';

interface StudentEnrollment {
  id: string;
  student_id: string;
  class_id: string | null;
  enrollment_type: string;
  status: string;
  first_name: string | null;
  last_name: string | null;
  matricule: string | null;
  photo_url: string | null;
  class_name: string | null;
  class_level: string | null;
  birth_date: string | null;
  birth_place: string | null;
  gender: string | null;
  address: string | null;
}

interface Class {
  id: string;
  name: string;
  level: string | null;
  student_count: number;
}

interface Class {
  id: string;
  name: string;
  level: string | null;
}


function formatDate(d: string | null): string {
  if (!d) return '—';
  const [y, m, day] = d.split('-');
  if (!y || !m || !day) return d;
  return `${day}/${m}/${y}`;
}

/** Nom de famille en majuscules (accents gérés : Koné -> KONÉ). */
function displayLastName(name: string | null): string {
  return (name ?? '').trim().toLocaleUpperCase('fr-FR');
}

/** Prénom avec la première lettre en majuscule, le reste inchangé. */
function displayFirstName(name: string | null): string {
  const value = (name ?? '').trim();
  if (!value) return '';
  return value.charAt(0).toLocaleUpperCase('fr-FR') + value.slice(1);
}

function LevelBadge({ level }: { level: string | null }) {
  if (!level) return <span className="text-slate-300 text-xs">—</span>;
  return (
    <span className="inline-block px-2 py-0.5 rounded-md bg-[#e0f2fe] text-[#0369a1] text-[11px] font-bold">
      {level}
    </span>
  );
}

function ClassBadge({ name }: { name: string | null }) {
  if (!name) return <span className="text-slate-300 text-xs">—</span>;
  return (
    <span className="inline-block px-2 py-0.5 rounded-md bg-[#ede9fe] text-[#6d28d9] text-[11px] font-bold">
      {name}
    </span>
  );
}

export default function StudentsMigration() {
  const { schoolId } = useAuth();
  const { years, selectedYear } = useYear();

  const currentYear = selectedYear;
  const plannedYear = years.find(y => y.status === 'PLANNED');

  const [classes, setClasses] = useState<Class[]>([]);
  const [students, setStudents] = useState<StudentEnrollment[]>([]);
  const [loading, setLoading] = useState(false);

  // Filtres
  const [search, setSearch] = useState('');
  const [filterLevel, setFilterLevel] = useState('');
  const [filterClass, setFilterClass] = useState('');

  // Alertes
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  // Modals
  const [showAddForm, setShowAddForm] = useState(false);
  const [showBulkModal, setShowBulkModal] = useState(false);
  const [newStudent, setNewStudent] = useState({ firstName: '', lastName: '', level: '', classId: '' });
  const [viewingProfile, setViewingProfile] = useState<{ id: string; className: string | null, enrollmentId?: string } | null>(null);
  const [migratingStudent, setMigratingStudent] = useState<StudentEnrollment | null>(null);
  const [migrationTargetClass, setMigrationTargetClass] = useState('');
  const [migrationType, setMigrationType] = useState<'PROMOTED' | 'REPEATED'>('PROMOTED');
  const [targetClasses, setTargetClasses] = useState<Class[]>([]);

  // Changement de classe (même année)
  const [transferringStudent, setTransferringStudent] = useState<StudentEnrollment | null>(null);
  const [transferTargetClass, setTransferTargetClass] = useState('');
  const [studentToDelete, setStudentToDelete] = useState<StudentEnrollment | null>(null);

  useEffect(() => {
    if (!schoolId) return;
    if (currentYear) {
      fetchClasses();
      fetchStudents();
    }
    if (plannedYear) fetchTargetClasses();
  }, [currentYear, plannedYear, schoolId]);

  useEffect(() => {
    const onRefresh = () => {
      if (!schoolId) return;
      if (currentYear) {
        fetchClasses();
        fetchStudents();
      }
      if (plannedYear) fetchTargetClasses();
    };
    window.addEventListener('orion:sync-completed', onRefresh);
    window.addEventListener('orion:license-validated', onRefresh);
    return () => {
      window.removeEventListener('orion:sync-completed', onRefresh);
      window.removeEventListener('orion:license-validated', onRefresh);
    };
  }, [currentYear, plannedYear, schoolId]);

  const fetchClasses = async () => {
    try {
      const res: Class[] = await invoke('get_classes', { schoolId: schoolId, academicYearId: currentYear!.id });
      setClasses(res);
    } catch (e) { console.error(e); }
  };

  const fetchTargetClasses = async () => {
    try {
      const res: Class[] = await invoke('get_classes', { schoolId: schoolId, academicYearId: plannedYear!.id });
      setTargetClasses(res);
    } catch (e) { console.error(e); }
  };

  const fetchStudents = async () => {
    if (!currentYear) return;
    setLoading(true);
    try {
      const res: StudentEnrollment[] = await invoke('get_students', {
        schoolId: schoolId,
        academicYearId: currentYear.id,
        classId: null,
        includePhotos: false,
      });
      setStudents(res);
    } catch (e: any) {
      setError(e.toString());
    } finally {
      setLoading(false);
    }
  };

  const handleAddStudent = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newStudent.classId) {
      setError('Veuillez sélectionner une classe.');
      return;
    }
    try {
      await invoke('create_student', {
        schoolId: schoolId,
        academicYearId: currentYear!.id,
        firstName: newStudent.firstName,
        lastName: newStudent.lastName,
        classId: newStudent.classId || null,
      });
      setShowAddForm(false);
      setNewStudent({ firstName: '', lastName: '', level: '', classId: '' });
      fetchStudents();
      showSuccess('Élève inscrit avec succès.');
    } catch (err: any) {
      setError(err.toString());
    }
  };

  const handleDeleteStudent = (s: StudentEnrollment) => {
    setStudentToDelete(s);
  };

  const confirmDeleteStudent = async () => {
    if (!studentToDelete) return;
    try {
      await invoke('delete_enrollment', { id: studentToDelete.id });
      fetchStudents();
      showSuccess('Inscription supprimée.');
    } catch (err: any) {
      setError(err.toString());
    } finally {
      setStudentToDelete(null);
    }
  };

  const handleMigrate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!migratingStudent || !plannedYear) return;
    try {
      await invoke('migrate_student', {
        schoolId: schoolId,
        studentId: migratingStudent.student_id,
        targetAcademicYearId: plannedYear.id,
        targetClassId: migrationTargetClass || null,
        enrollmentType: migrationType,
      });
      setMigratingStudent(null);
      setMigrationTargetClass('');
      showSuccess(`Élève ${migrationType === 'PROMOTED' ? 'promu' : 'redoublant'} enregistré pour ${plannedYear.name}.`);
    } catch (err: any) {
      setError(err.toString());
    }
  };

  const handleTransferClass = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!transferringStudent) return;
    try {
      await invoke('transfer_class_within_year', {
        enrollmentId: transferringStudent.id,
        newClassId: transferTargetClass || null,
      });
      setTransferringStudent(null);
      setTransferTargetClass('');
      await fetchStudents();
      showSuccess(`Changement de classe effectué pour ${transferringStudent.last_name} ${transferringStudent.first_name}.`);
    } catch (err: any) {
      setError(err.toString());
    }
  };

  const showSuccess = (msg: string) => {
    setSuccess(msg);
    setTimeout(() => setSuccess(null), 3000);
  };

  // Niveaux uniques pour le filtre
  const levels = [...new Set(students.map(s => s.class_level).filter(Boolean))] as string[];

  // Classes proposées au formulaire d'inscription (filtrées par niveau choisi)
  const classesForLevel = newStudent.level
    ? classes.filter(c => (c.level ?? '') === newStudent.level)
    : classes;

  // Filtrage
  const filtered = students.filter(s => {
    const fullName = `${s.last_name ?? ''} ${s.first_name ?? ''}`.toLowerCase();
    const mat = (s.matricule ?? '').toLowerCase();
    const q = search.toLowerCase();
    const matchSearch = !search || fullName.includes(q) || mat.includes(q);
    const matchLevel = !filterLevel || s.class_level === filterLevel;
    const matchClass = !filterClass || s.class_id === filterClass;
    return matchSearch && matchLevel && matchClass;
  });

  const isReadOnly = currentYear?.status === 'CLOSED' || currentYear?.status === 'ARCHIVED';

  if (!currentYear) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-slate-400">
        <BookOpen size={48} strokeWidth={1} className="mb-3 opacity-40" />
        <p className="text-sm">Sélectionnez une année scolaire dans la barre latérale.</p>
      </div>
    );
  }

  return (
    <div className="px-8 pt-6 pb-4 w-full h-full flex flex-col bg-[#f8f9fc]">

      {/* En-tête */}
      <div className="mb-5 flex items-center justify-between flex-shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-[#1e293b] tracking-tight">Élèves & Inscriptions</h2>
          <p className="text-slate-500 mt-0.5 text-[13px]">
            Année : <span className="font-semibold text-[#4f46e5]">{currentYear.name}</span>
            <span> · {students.length} élève(s)</span>
          </p>
        </div>
        <div className="flex gap-2">
          {!isReadOnly && (
            <>
              <button
                onClick={() => setShowAddForm(true)}
                className="flex items-center gap-2 bg-[#4f46e5] hover:bg-[#4338ca] text-white px-4 py-2.5 rounded-xl text-sm font-semibold transition-all shadow-[0_4px_14px_0_rgb(79,70,229,0.4)]"
              >
                <UserPlus size={16} />
                Inscrire un élève
              </button>
              {plannedYear && (
                <button
                  onClick={() => setShowBulkModal(true)}
                  className="flex items-center gap-2 bg-[#1e293b] hover:bg-[#0f172a] text-white px-4 py-2.5 rounded-xl text-sm font-semibold transition-all shadow-[0_4px_14px_0_rgb(30,41,59,0.4)]"
                >
                  <Users size={16} />
                  Passage en masse
                </button>
              )}
            </>
          )}
        </div>
      </div>

      {/* Alertes */}
      {error && (
        <div className="flex items-center gap-2 mb-4 bg-red-50 text-red-600 border border-red-100 p-3 rounded-xl text-sm flex-shrink-0">
          <AlertCircle size={16} />
          <span>{error}</span>
          <button onClick={() => setError(null)} className="ml-auto"><X size={14} /></button>
        </div>
      )}
      {success && (
        <div className="flex items-center gap-2 mb-4 bg-green-50 text-green-700 border border-green-100 p-3 rounded-xl text-sm flex-shrink-0">
          <Check size={16} />
          <span>{success}</span>
        </div>
      )}
      {/* Formulaire d'ajout rapide (inline) */}
      {showAddForm && (
        <div className="bg-white rounded-2xl p-5 border border-slate-100 shadow-sm mb-5 flex-shrink-0">
          <div className="flex items-center justify-between mb-4">
            <h3 className="text-[15px] font-bold text-slate-800">Nouvelle inscription — {currentYear.name}</h3>
            <button onClick={() => { setShowAddForm(false); setNewStudent({ firstName: '', lastName: '', level: '', classId: '' }); }} className="text-slate-400 hover:text-slate-600 p-1"><X size={18} /></button>
          </div>
          <form onSubmit={handleAddStudent} className="grid grid-cols-1 md:grid-cols-5 gap-4 items-end">
            <div>
              <label className="block text-[12px] font-semibold text-slate-700 mb-1.5">Prénom <span className="text-[#4f46e5]">*</span></label>
              <input required placeholder="Ex : Mamadou" value={newStudent.firstName} onChange={e => setNewStudent({ ...newStudent, firstName: e.target.value })}
                className="w-full px-4 py-2 bg-slate-50 border border-slate-200 rounded-xl text-[13.5px] outline-none focus:ring-2 focus:ring-[#4f46e5]/20 focus:border-[#4f46e5] placeholder:text-slate-400" />
            </div>
            <div>
              <label className="block text-[12px] font-semibold text-slate-700 mb-1.5">Nom <span className="text-[#4f46e5]">*</span></label>
              <input required placeholder="Ex : KONE" value={newStudent.lastName} onChange={e => setNewStudent({ ...newStudent, lastName: e.target.value })}
                className="w-full px-4 py-2 bg-slate-50 border border-slate-200 rounded-xl text-[13.5px] outline-none focus:ring-2 focus:ring-[#4f46e5]/20 focus:border-[#4f46e5] placeholder:text-slate-400" />
            </div>
            <div>
              <label className="block text-[12px] font-semibold text-slate-700 mb-1.5">Niveau scolaire</label>
              <LevelDropdown
                value={newStudent.level}
                onChange={level => setNewStudent(s => {
                  const cls = classes.find(c => c.id === s.classId);
                  const keep = cls !== undefined && (!level || cls.level === level);
                  return { ...s, level, classId: keep ? s.classId : '' };
                })}
              />
            </div>
            <div>
              <label className="block text-[12px] font-semibold text-slate-700 mb-1.5">Classe <span className="text-[#4f46e5]">*</span></label>
              <AnimatedSelect
                value={newStudent.classId}
                onChange={val => {
                  const cls = classes.find(c => c.id === val);
                  setNewStudent(prev => ({
                    ...prev,
                    classId: val,
                    level: cls?.level ?? prev.level,
                  }));
                }}
                placeholder={classesForLevel.length > 0 ? '— Choisir une classe —' : 'Aucune classe disponible'}
                options={classesForLevel.map(c => ({
                  value: c.id,
                  label: c.name + (c.level ? ` — ${c.level}` : ''),
                }))}
                className="w-full"
              />
            </div>
            <div className="flex gap-2">
              <button type="button" onClick={() => { setShowAddForm(false); setNewStudent({ firstName: '', lastName: '', level: '', classId: '' }); }}
                className="flex-1 px-4 py-2 border border-slate-200 rounded-xl text-slate-600 text-[13px] font-medium hover:bg-slate-50 transition-colors">
                Annuler
              </button>
              <button type="submit"
                className="flex-1 bg-[#4f46e5] hover:bg-[#4338ca] text-white px-4 py-2 rounded-xl text-[13px] font-semibold transition-colors">
                Inscrire
              </button>
            </div>
          </form>
        </div>
      )}


      {/* Barre de filtres */}
      <div className="flex items-center gap-3 mb-4 flex-shrink-0">
        <div className="relative flex-1 max-w-sm">
          <Search className="absolute left-3 top-1/2 -translate-y-1/2 text-slate-400" size={15} />
          <input
            type="text"
            placeholder="Rechercher par nom ou matricule..."
            value={search}
            onChange={e => setSearch(e.target.value)}
            className="w-full pl-9 pr-4 py-2.5 bg-white border border-slate-200 rounded-xl text-[13px] outline-none focus:ring-2 focus:ring-[#4f46e5]/20 focus:border-[#4f46e5] placeholder:text-slate-400 text-slate-700"
          />
        </div>

        <AnimatedSelect
          value={filterLevel}
          onChange={setFilterLevel}
          placeholder="Tous les niveaux"
          options={levels.map(l => ({ value: l, label: l }))}
          className="w-48 shrink-0"
        />

        <AnimatedSelect
          value={filterClass}
          onChange={setFilterClass}
          placeholder="Toutes les classes"
          options={classes.map(c => ({ value: c.id, label: c.name }))}
          className="w-52 shrink-0"
        />
      </div>

      {/* Tableau */}
      <div className="flex-1 bg-white rounded-2xl border border-slate-100 shadow-sm overflow-hidden flex flex-col min-h-0">
        <div className="overflow-y-auto flex-1">
          <table className="w-full text-left border-collapse text-[13px]">
            <thead>
              <tr className="sticky top-0 bg-white border-b border-slate-100 z-10">
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Matricule</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Élève</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Sexe</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Date de naissance</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Adresse</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Niveau</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider">Classe actuelle</th>
                <th className="py-2.5 px-4 text-[11px] font-bold text-slate-400 uppercase tracking-wider text-right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {loading ? (
                <tr><td colSpan={8} className="p-10 text-center text-slate-400 text-sm">Chargement...</td></tr>
              ) : filtered.length === 0 ? (
                <tr>
                  <td colSpan={8} className="p-10 text-center">
                    <div className="flex flex-col items-center gap-2 text-slate-400">
                      <GraduationCap size={36} strokeWidth={1} className="opacity-40" />
                      <p className="text-sm">Aucun élève trouvé.</p>
                    </div>
                  </td>
                </tr>
              ) : (
                filtered.map(s => (
                  <tr key={s.id} className="border-b border-slate-50 hover:bg-slate-50/60 transition-colors group">
                    <td className="py-1.5 px-4 font-mono text-[12px] text-slate-500 font-semibold leading-tight">
                      {s.matricule || <span className="text-slate-300 italic">—</span>}
                    </td>
                    <td className="py-1.5 px-4">
                      <p className="font-normal text-slate-700 leading-tight">
                        {displayLastName(s.last_name)} {displayFirstName(s.first_name)}
                      </p>
                    </td>
                    <td className="py-1.5 px-4 text-slate-500 leading-tight">
                      {s.gender === 'M' ? 'M' : s.gender === 'F' ? 'F' : <span className="text-slate-300">—</span>}
                    </td>
                    <td className="py-1.5 px-4 text-slate-600 leading-tight">{formatDate(s.birth_date)}</td>
                    <td className="py-1.5 px-4 text-slate-600 leading-tight">{s.address || <span className="text-slate-300">—</span>}</td>
                    <td className="py-1.5 px-4"><LevelBadge level={s.class_level} /></td>
                    <td className="py-1.5 px-4"><ClassBadge name={s.class_name} /></td>
                    <td className="py-1.5 px-4">
                      <div className="flex items-center justify-end gap-1.5">
                        {/* Modifier / Voir (ouvre le profil) */}
                        <button
                          onClick={() => setViewingProfile({ id: s.student_id, className: s.class_name, enrollmentId: s.id })}
                          title={isReadOnly ? "Voir le profil" : "Modifier"}
                          className={`w-8 h-8 flex items-center justify-center rounded-lg bg-slate-50 transition-colors ${isReadOnly ? 'hover:bg-[#e0f2fe] hover:text-[#0369a1] text-slate-400' : 'hover:bg-[#fef9c3] hover:text-[#a16207] text-slate-400'}`}
                        >
                          {isReadOnly ? <Eye size={14} /> : <Pencil size={14} />}
                        </button>
                        
                        {!isReadOnly && (
                          <>
                            {/* Changement de classe (même année) */}
                            <button
                              onClick={() => { setTransferringStudent(s); setTransferTargetClass(s.class_id || ''); }}
                              title="Changer de classe (même année)"
                              className="w-8 h-8 flex items-center justify-center rounded-lg bg-slate-50 hover:bg-[#fef9c3] hover:text-[#a16207] text-slate-400 transition-colors"
                            >
                              <ArrowRightLeft size={14} />
                            </button>
                            {/* Passage année suivante */}
                            {plannedYear && (
                              <button
                                onClick={() => { setMigratingStudent(s); setMigrationTargetClass(''); }}
                                title={`Préparer le passage vers ${plannedYear.name}`}
                                className="w-8 h-8 flex items-center justify-center rounded-lg bg-slate-50 hover:bg-[#ede9fe] hover:text-[#7c3aed] text-slate-400 transition-colors"
                              >
                                <ArrowRight size={14} />
                              </button>
                            )}
                            {/* Supprimer */}
                            <button
                              onClick={() => handleDeleteStudent(s)}
                              title="Supprimer l'inscription"
                              className="w-8 h-8 flex items-center justify-center rounded-lg bg-slate-50 hover:bg-red-50 hover:text-red-500 text-slate-400 transition-colors"
                            >
                              <Trash2 size={14} />
                            </button>
                          </>
                        )}
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>

        {/* Pied de tableau */}
        {filtered.length > 0 && (
          <div className="px-5 py-3 border-t border-slate-100 bg-slate-50/50 text-[12px] text-slate-400 flex-shrink-0">
            {filtered.length} élève(s) affiché(s) sur {students.length}
          </div>
        )}
      </div>

      {/* Modal : Passage de classe */}
      {migratingStudent && (
        <div className="absolute inset-0 bg-black/40 backdrop-blur-sm z-50 flex items-center justify-center p-4">
          <div className="bg-white rounded-2xl p-6 max-w-md w-full shadow-2xl">
            <div className="flex items-center justify-between mb-5">
              <h3 className="text-lg font-bold text-slate-800">Passage de classe</h3>
              <button onClick={() => setMigratingStudent(null)} className="text-slate-400 hover:text-slate-600 bg-slate-50 hover:bg-slate-100 rounded-full p-1.5 transition-colors">
                <X size={18} />
              </button>
            </div>
            <p className="text-slate-500 text-[13px] mb-5">
              Préparer l'inscription de <strong className="text-slate-700">{migratingStudent.last_name} {migratingStudent.first_name}</strong> pour <span className="text-[#4f46e5] font-semibold">{plannedYear?.name}</span>.
            </p>
            <form onSubmit={handleMigrate} className="space-y-4">
              <div>
                <label className="block text-[12px] font-semibold text-slate-700 mb-2">Décision du conseil</label>
                <div className="flex bg-slate-100 p-1 rounded-xl">
                  <button type="button" onClick={() => setMigrationType('PROMOTED')}
                    className={`flex-1 py-2 text-[13px] font-semibold rounded-lg flex justify-center items-center gap-2 transition-all ${migrationType === 'PROMOTED' ? 'bg-white text-emerald-600 shadow-sm' : 'text-slate-500 hover:text-slate-700'}`}>
                    <GraduationCap size={16} /> Promotion
                  </button>
                  <button type="button" onClick={() => setMigrationType('REPEATED')}
                    className={`flex-1 py-2 text-[13px] font-semibold rounded-lg flex justify-center items-center gap-2 transition-all ${migrationType === 'REPEATED' ? 'bg-white text-amber-600 shadow-sm' : 'text-slate-500 hover:text-slate-700'}`}>
                    <RepeatIcon size={16} /> Redoublement
                  </button>
                </div>
              </div>
              <div>
                <label className="block text-[12px] font-semibold text-slate-700 mb-2">Classe cible (optionnel)</label>
                <AnimatedSelect
                  value={migrationTargetClass}
                  onChange={setMigrationTargetClass}
                  placeholder="— Sans classe —"
                  options={targetClasses.map(c => ({ value: c.id, label: c.name }))}
                  className="w-full"
                />
                {targetClasses.length === 0 && (
                  <p className="text-[11px] text-amber-600 mt-2">Aucune classe définie pour l'année planifiée.</p>
                )}
              </div>
              <div className="flex gap-3 pt-2">
                <button type="button" onClick={() => setMigratingStudent(null)}
                  className="flex-1 px-4 py-2.5 rounded-xl border border-slate-200 text-slate-600 text-sm font-medium hover:bg-slate-50 transition-colors">
                  Annuler
                </button>
                <button type="submit"
                  className="flex-1 px-4 py-2.5 rounded-xl bg-[#4f46e5] hover:bg-[#4338ca] text-white text-sm font-semibold transition-colors">
                  Confirmer
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Modal : Changement de classe (même année) */}
      {transferringStudent && (
        <div className="absolute inset-0 bg-black/40 backdrop-blur-sm z-50 flex items-center justify-center p-4">
          <div className="bg-white rounded-2xl p-6 max-w-md w-full shadow-2xl">
            <div className="flex items-center justify-between mb-5">
              <h3 className="text-lg font-bold text-slate-800">Changer de classe</h3>
              <button onClick={() => setTransferringStudent(null)} className="text-slate-400 hover:text-slate-600 bg-slate-50 hover:bg-slate-100 rounded-full p-1.5 transition-colors">
                <X size={18} />
              </button>
            </div>
            <p className="text-slate-500 text-[13px] mb-5">
              Modifier la classe de <strong className="text-slate-700">{transferringStudent.last_name} {transferringStudent.first_name}</strong> pour l'année scolaire en cours.
            </p>
            <form onSubmit={handleTransferClass} className="space-y-4">
              <div>
                <label className="block text-[12px] font-semibold text-slate-700 mb-2">Nouvelle classe</label>
                <AnimatedSelect
                  value={transferTargetClass}
                  onChange={setTransferTargetClass}
                  placeholder="— Retirer de la classe actuelle —"
                  options={classes.map(c => ({ value: c.id, label: c.name }))}
                  className="w-full"
                />
              </div>
              <div className="flex gap-3 pt-2">
                <button type="button" onClick={() => setTransferringStudent(null)}
                  className="flex-1 px-4 py-2.5 rounded-xl border border-slate-200 text-slate-600 text-sm font-medium hover:bg-slate-50 transition-colors">
                  Annuler
                </button>
                <button type="submit"
                  className="flex-1 px-4 py-2.5 rounded-xl bg-[#f59e0b] hover:bg-[#d97706] text-white text-sm font-semibold transition-colors">
                  Confirmer
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Modal : Profil élève */}
      {viewingProfile && (
        <StudentProfileModal
          studentId={viewingProfile.id}
          enrollmentId={viewingProfile.enrollmentId}
          className={viewingProfile.className}
          readOnly={isReadOnly}
          onClose={() => setViewingProfile(null)}
          onUpdated={() => { fetchStudents(); showSuccess('Profil mis à jour.'); }}
          onMigrateRequest={
            plannedYear 
              ? () => {
                  const s = students.find(x => x.student_id === viewingProfile.id);
                  if (s) {
                    setViewingProfile(null);
                    setMigratingStudent(s);
                    setMigrationTargetClass('');
                  }
                }
              : undefined
          }
        />
      )}

      {showBulkModal && (
        <BulkMigrationModal
          onClose={() => setShowBulkModal(false)}
          onMigrated={() => {
            fetchStudents();
            showSuccess('Passage en masse effectué avec succès.');
          }}
        />
      )}

      {/* Delete Confirmation Modal */}
      {studentToDelete && (
        <div className="absolute inset-0 bg-black/50 backdrop-blur-sm flex items-center justify-center z-50 p-4 animate-fade-in">
          <div className="bg-white rounded-2xl w-full max-w-[400px] shadow-2xl overflow-hidden animate-scale-in p-6">
            <div className="flex items-center gap-3 text-red-600 mb-4">
              <div className="w-10 h-10 rounded-full bg-red-50 flex items-center justify-center flex-shrink-0">
                <AlertCircle size={20} />
              </div>
              <h3 className="text-[17px] font-bold text-slate-800">Confirmer la suppression</h3>
            </div>
            <p className="text-sm text-slate-600 mb-6">
              Êtes-vous sûr de vouloir supprimer l'inscription de <span className="font-bold text-slate-800">"{displayLastName(studentToDelete.last_name)} {displayFirstName(studentToDelete.first_name)}"</span> ? Cette action est irréversible.
            </p>
            <div className="flex gap-3">
              <button
                onClick={() => setStudentToDelete(null)}
                className="flex-1 px-4 py-2.5 rounded-xl border border-slate-200 text-slate-600 text-sm font-medium hover:bg-slate-50 transition-colors"
              >
                Annuler
              </button>
              <button
                onClick={confirmDeleteStudent}
                className="flex-1 px-4 py-2.5 rounded-xl bg-red-600 hover:bg-red-700 text-white text-sm font-semibold transition-colors flex items-center justify-center gap-2 shadow-md shadow-red-200"
              >
                <Trash2 size={15} /> Supprimer
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
