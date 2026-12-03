import { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  AlertCircle,
  BookMarked,
  BookOpen,
  CheckCircle2,
  Download,
  FileSpreadsheet,
  GraduationCap,
  Layers,
  Receipt,
  RefreshCw,
  Upload,
  UserCog,
  XCircle,
} from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { useAuth } from '../contexts/AuthContext';
import { useYear } from '../contexts/YearContext';
import {
  buildClassesExportBase64,
  buildErrorReportBase64,
  buildFeesExportBase64,
  buildLibraryExportBase64,
  buildStaffExportBase64,
  buildStudentsExportBase64,
  buildSubjectsExportBase64,
  buildTemplateWorkbookBase64,
  validateClassImportRows,
  validateFeeImportRows,
  validateLibraryImportRows,
  validateStaffImportRows,
  validateStudentImportRows,
  validateSubjectImportRows,
  type BatchImportReport,
  type ClassImportRow,
  type DuplicateMode,
  type ExistingClassSummary,
  type ExistingFeeSummary,
  type ExistingLibraryBookSummary,
  type ExistingLibraryCategorySummary,
  type ExistingStaffSummary,
  type ExistingStudentSummary,
  type ExistingSubjectClassSummary,
  type FeeImportRow,
  type ImportModuleKey,
  type LibraryBookImportRow,
  type PreviewEntry,
  type StaffImportRow,
  type StructureReferences,
  type StudentImportRow,
  type SubjectImportRow,
} from '../lib/excelImportExport';

const MODULE_META: Record<
  ImportModuleKey,
  {
    label: string;
    requiresYear: boolean;
    templateFileName: string;
    exportPrefix: string;
    titlePrefix: string;
    description: string;
    exportTargetLabel: string;
  }
> = {
  staff: {
    label: 'Personnel',
    requiresYear: false,
    templateFileName: 'Modele_Import_Personnel_Orion.xlsx',
    exportPrefix: 'Export_Personnel',
    titlePrefix: 'Personnel',
    description: 'Fichier Excel avec les en-têtes RH exacts et un onglet Guide.',
    exportTargetLabel: 'du personnel',
  },
  classes: {
    label: 'Classes',
    requiresYear: true,
    templateFileName: 'Modele_Import_Classes_Orion.xlsx',
    exportPrefix: 'Export_Classes',
    titlePrefix: 'Classes',
    description: 'Crée les classes et, si besoin, leurs sections, niveaux et séries.',
    exportTargetLabel: 'des classes',
  },
  subjects: {
    label: 'Matières',
    requiresYear: true,
    templateFileName: 'Modele_Import_Matieres_Orion.xlsx',
    exportPrefix: 'Export_Matieres',
    titlePrefix: 'Matières & Affectations',
    description: 'Matières, coefficients par classe et affectation optionnelle du professeur.',
    exportTargetLabel: 'des matières',
  },
  students: {
    label: 'Élèves',
    requiresYear: true,
    templateFileName: 'Modele_Import_Eleves_Orion.xlsx',
    exportPrefix: 'Export_Eleves',
    titlePrefix: 'Élèves & Inscriptions',
    description: "Fiches élèves, contacts tuteurs et inscription dans la classe de l'année active.",
    exportTargetLabel: 'des élèves',
  },
  fees: {
    label: 'Tarifs',
    requiresYear: true,
    templateFileName: 'Modele_Import_Tarifs_Orion.xlsx',
    exportPrefix: 'Export_Tarifs',
    titlePrefix: 'Tarifs & Frais scolaires',
    description: "Frais de scolarité et tarifs par portée (toute l'école, classe ou niveau).",
    exportTargetLabel: 'des tarifs',
  },
  library: {
    label: 'Bibliothèque',
    requiresYear: false,
    templateFileName: 'Modele_Import_Bibliotheque_Orion.xlsx',
    exportPrefix: 'Export_Bibliotheque',
    titlePrefix: 'Catalogue Bibliothèque',
    description: 'Ouvrages, catégories créées automatiquement et génération des exemplaires.',
    exportTargetLabel: 'du catalogue bibliothèque',
  },
};

function triggerBrowserBase64Download(fileName: string, base64Content: string) {
  const binary = atob(base64Content);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  const blob = new Blob([bytes], {
    type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName;
  link.click();
  URL.revokeObjectURL(url);
}

async function saveExcelFile(fileName: string, base64Content: string): Promise<string> {
  try {
    const savedPath = await invoke<string>('write_download_file', {
      fileName,
      base64Content,
    });
    return savedPath;
  } catch {
    triggerBrowserBase64Download(fileName, base64Content);
    return fileName;
  }
}

export default function ImportExportTab() {
  const { schoolId } = useAuth();
  const { selectedYear } = useYear();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const modalContainer = useMemo(
    () =>
      (typeof document !== 'undefined' ? document.querySelector('main')?.parentElement : null) ??
      document.body,
    [],
  );

  const [selectedModule, setSelectedModule] = useState<ImportModuleKey>('staff');
  const [duplicateMode, setDuplicateMode] = useState<DuplicateMode>('skip');
  const [filterStatus, setFilterStatus] = useState<'all' | 'valid' | 'error'>('all');

  const [staffData, setStaffData] = useState<Array<Record<string, any>>>([]);
  const [classesData, setClassesData] = useState<ExistingClassSummary[]>([]);
  const [classSubjectsData, setClassSubjectsData] = useState<ExistingSubjectClassSummary[]>([]);
  const [studentsData, setStudentsData] = useState<ExistingStudentSummary[]>([]);
  const [feesData, setFeesData] = useState<ExistingFeeSummary[]>([]);
  const [libraryBooksData, setLibraryBooksData] = useState<ExistingLibraryBookSummary[]>([]);
  const [refs, setRefs] = useState<StructureReferences>({});
  const [loadingContext, setLoadingContext] = useState(false);

  const [fileName, setFileName] = useState<string | null>(null);
  const [staffPreview, setStaffPreview] = useState<PreviewEntry<StaffImportRow>[]>([]);
  const [classesPreview, setClassesPreview] = useState<PreviewEntry<ClassImportRow>[]>([]);
  const [subjectsPreview, setSubjectsPreview] = useState<PreviewEntry<SubjectImportRow>[]>([]);
  const [studentsPreview, setStudentsPreview] = useState<PreviewEntry<StudentImportRow>[]>([]);
  const [feesPreview, setFeesPreview] = useState<PreviewEntry<FeeImportRow>[]>([]);
  const [libraryPreview, setLibraryPreview] = useState<PreviewEntry<LibraryBookImportRow>[]>([]);

  const [busyAction, setBusyAction] = useState<'template' | 'export' | 'import' | null>(null);
  const [banner, setBanner] = useState<{ type: 'success' | 'error'; text: string } | null>(null);
  const [lastReport, setLastReport] = useState<BatchImportReport | null>(null);

  const [confirmDialog, setConfirmDialog] = useState<{ kind: 'template' | 'export' } | null>(null);
  const [notifyDialog, setNotifyDialog] = useState<{
    type: 'success' | 'error';
    title: string;
    message: string;
  } | null>(null);

  const loadModuleContext = async () => {
    if (!schoolId) return;
    setLoadingContext(true);
    try {
      const [staffList, sections, levels, series, libCats, libBooks] = await Promise.all([
        invoke<Array<Record<string, any>>>('get_staff', { schoolId, includePhotos: false }).catch(() => []),
        invoke<Array<{ id: string; name: string }>>('get_sections', { schoolId }).catch(() => []),
        invoke<Array<{ id: string; section_id: string; name: string }>>('get_levels', { schoolId }).catch(() => []),
        invoke<Array<{ id: string; level_id: string; name: string }>>('get_series', { schoolId }).catch(() => []),
        invoke<ExistingLibraryCategorySummary[]>('get_library_categories', { schoolId }).catch(() => []),
        invoke<ExistingLibraryBookSummary[]>('get_library_books', {
          schoolId,
          categoryId: null,
          search: null,
        }).catch(() => []),
      ]);
      setStaffData(staffList);
      setLibraryBooksData(libBooks);

      if (selectedYear?.id) {
        const [cls, subCls, studs, fees] = await Promise.all([
          invoke<ExistingClassSummary[]>('get_classes', {
            schoolId,
            academicYearId: selectedYear.id,
          }).catch(() => []),
          invoke<ExistingSubjectClassSummary[]>('get_all_class_subjects', {
            schoolId,
            academicYearId: selectedYear.id,
          }).catch(() => []),
          invoke<ExistingStudentSummary[]>('get_students_export', {
            schoolId,
            academicYearId: selectedYear.id,
          }).catch(() => []),
          invoke<ExistingFeeSummary[]>('get_fee_structures', {
            schoolId,
            academicYearId: selectedYear.id,
          }).catch(() => []),
        ]);
        setClassesData(cls);
        setClassSubjectsData(subCls);
        setStudentsData(studs);
        setFeesData(fees);
        setRefs({
          sections,
          levels,
          series,
          classes: cls.map((c) => ({ id: c.id, name: c.name })),
          staff: staffList as ExistingStaffSummary[],
          libraryCategories: libCats,
        });
      } else {
        setClassesData([]);
        setClassSubjectsData([]);
        setStudentsData([]);
        setFeesData([]);
        setRefs({
          sections,
          levels,
          series,
          classes: [],
          staff: staffList as ExistingStaffSummary[],
          libraryCategories: libCats,
        });
      }
    } finally {
      setLoadingContext(false);
    }
  };

  useEffect(() => {
    void loadModuleContext();
  }, [schoolId, selectedYear?.id]);

  const resetImportState = () => {
    setFileName(null);
    setStaffPreview([]);
    setClassesPreview([]);
    setSubjectsPreview([]);
    setStudentsPreview([]);
    setFeesPreview([]);
    setLibraryPreview([]);
    setLastReport(null);
    setBanner(null);
    setFilterStatus('all');
    if (fileInputRef.current) fileInputRef.current.value = '';
  };

  const handleModuleChange = (next: ImportModuleKey) => {
    setSelectedModule(next);
    resetImportState();
  };

  const handleDownloadTemplate = () => {
    if (!schoolId) return;
    setConfirmDialog({ kind: 'template' });
  };

  const runDownloadTemplate = async () => {
    if (!schoolId) return;
    setBusyAction('template');
    setBanner(null);
    try {
      const b64 = buildTemplateWorkbookBase64(selectedModule, refs);
      const targetName = MODULE_META[selectedModule].templateFileName;
      const saved = await saveExcelFile(targetName, b64);
      setNotifyDialog({
        type: 'success',
        title: 'Modèle téléchargé',
        message: `Le modèle Excel a bien été enregistré : ${saved}`,
      });
    } catch (err: any) {
      setNotifyDialog({
        type: 'error',
        title: 'Échec du téléchargement',
        message: `Erreur génération du modèle : ${err?.message || String(err)}`,
      });
    } finally {
      setBusyAction(null);
    }
  };

  const handleExportCurrent = () => {
    if (!schoolId) return;
    if (MODULE_META[selectedModule].requiresYear && !selectedYear?.id) {
      setBanner({
        type: 'error',
        text: `Sélectionnez ou ouvrez d'abord une année scolaire pour exporter ${MODULE_META[selectedModule].exportTargetLabel}.`,
      });
      return;
    }
    setConfirmDialog({ kind: 'export' });
  };

  const runExportCurrent = async () => {
    if (!schoolId) return;
    setBusyAction('export');
    setBanner(null);
    try {
      const dateTag = new Date().toISOString().slice(0, 10);
      let b64 = '';
      let exportedCount = 0;
      if (selectedModule === 'staff') {
        b64 = buildStaffExportBase64(staffData);
        exportedCount = staffData.length;
      } else if (selectedModule === 'classes') {
        b64 = buildClassesExportBase64(classesData, refs);
        exportedCount = classesData.length;
      } else if (selectedModule === 'subjects') {
        b64 = buildSubjectsExportBase64(classSubjectsData, refs);
        exportedCount = classSubjectsData.length;
      } else if (selectedModule === 'students') {
        b64 = buildStudentsExportBase64(studentsData);
        exportedCount = studentsData.length;
      } else if (selectedModule === 'fees') {
        b64 = buildFeesExportBase64(feesData);
        exportedCount = feesData.length;
      } else {
        b64 = buildLibraryExportBase64(libraryBooksData);
        exportedCount = libraryBooksData.length;
      }
      const targetName = `${MODULE_META[selectedModule].exportPrefix}_${dateTag}.xlsx`;
      const saved = await saveExcelFile(targetName, b64);
      setNotifyDialog({
        type: 'success',
        title: 'Export terminé',
        message: `Export enregistré (${exportedCount} ligne(s)) : ${saved}`,
      });
    } catch (err: any) {
      setNotifyDialog({
        type: 'error',
        title: "Échec de l'export",
        message: `Erreur lors de l'export : ${err?.message || String(err)}`,
      });
    } finally {
      setBusyAction(null);
    }
  };

  const handleConfirmAction = async () => {
    const kind = confirmDialog?.kind;
    setConfirmDialog(null);
    if (kind === 'template') {
      await runDownloadTemplate();
    } else if (kind === 'export') {
      await runExportCurrent();
    }
  };

  const handleFilePicked = async (file: File | undefined) => {
    if (!file) return;
    setBanner(null);
    setLastReport(null);
    try {
      const buffer = await file.arrayBuffer();
      setFileName(file.name);
      const staffRefs = (refs.staff ?? []) as ExistingStaffSummary[];
      setStaffPreview([]);
      setClassesPreview([]);
      setSubjectsPreview([]);
      setStudentsPreview([]);
      setFeesPreview([]);
      setLibraryPreview([]);

      let parsedLength = 0;
      if (selectedModule === 'staff') {
        const preview = validateStaffImportRows(buffer, staffRefs);
        setStaffPreview(preview);
        parsedLength = preview.length;
      } else if (selectedModule === 'classes') {
        const preview = validateClassImportRows(buffer, classesData, staffRefs);
        setClassesPreview(preview);
        parsedLength = preview.length;
      } else if (selectedModule === 'subjects') {
        const preview = validateSubjectImportRows(buffer, classesData, classSubjectsData, staffRefs);
        setSubjectsPreview(preview);
        parsedLength = preview.length;
      } else if (selectedModule === 'students') {
        const preview = validateStudentImportRows(buffer, studentsData, classesData);
        setStudentsPreview(preview);
        parsedLength = preview.length;
      } else if (selectedModule === 'fees') {
        const preview = validateFeeImportRows(buffer, feesData, classesData);
        setFeesPreview(preview);
        parsedLength = preview.length;
      } else {
        const preview = validateLibraryImportRows(buffer, libraryBooksData);
        setLibraryPreview(preview);
        parsedLength = preview.length;
      }

      if (parsedLength === 0) {
        setBanner({
          type: 'error',
          text: "Aucune ligne exploitable détectée dans la feuille 'Données' (vérifiez les en-têtes du modèle).",
        });
      }
    } catch (err: any) {
      setBanner({
        type: 'error',
        text: `Impossible de lire ce fichier Excel : ${err?.message || String(err)}`,
      });
    }
  };

  const activePreview: Array<
    | PreviewEntry<StaffImportRow>
    | PreviewEntry<ClassImportRow>
    | PreviewEntry<SubjectImportRow>
    | PreviewEntry<StudentImportRow>
    | PreviewEntry<FeeImportRow>
    | PreviewEntry<LibraryBookImportRow>
  > =
    selectedModule === 'staff'
      ? staffPreview
      : selectedModule === 'classes'
        ? classesPreview
        : selectedModule === 'subjects'
          ? subjectsPreview
          : selectedModule === 'students'
            ? studentsPreview
            : selectedModule === 'fees'
              ? feesPreview
              : libraryPreview;

  const createCount = activePreview.filter((r) => r.status === 'create').length;
  const updateCount = activePreview.filter((r) => r.status === 'update').length;
  const errorCount = activePreview.filter((r) => r.status === 'error').length;
  const validCount = createCount + updateCount;

  const visiblePreview = activePreview.filter((r) => {
    if (filterStatus === 'valid') return r.status !== 'error';
    if (filterStatus === 'error') return r.status === 'error';
    return true;
  });

  const handleRunImport = async () => {
    if (!schoolId || validCount === 0) return;
    if (MODULE_META[selectedModule].requiresYear && !selectedYear?.id) {
      setBanner({
        type: 'error',
        text: "Aucune année scolaire active sélectionnée pour cet import.",
      });
      return;
    }

    setBusyAction('import');
    setBanner(null);
    try {
      let report: BatchImportReport;
      if (selectedModule === 'staff') {
        report = await invoke<BatchImportReport>('import_staff_batch', {
          schoolId,
          rows: staffPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      } else if (selectedModule === 'classes') {
        report = await invoke<BatchImportReport>('import_classes_batch', {
          schoolId,
          academicYearId: selectedYear!.id,
          rows: classesPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      } else if (selectedModule === 'subjects') {
        report = await invoke<BatchImportReport>('import_subjects_batch', {
          schoolId,
          academicYearId: selectedYear!.id,
          rows: subjectsPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      } else if (selectedModule === 'students') {
        report = await invoke<BatchImportReport>('import_students_batch', {
          schoolId,
          academicYearId: selectedYear!.id,
          rows: studentsPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      } else if (selectedModule === 'fees') {
        report = await invoke<BatchImportReport>('import_fees_batch', {
          schoolId,
          academicYearId: selectedYear!.id,
          rows: feesPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      } else {
        report = await invoke<BatchImportReport>('import_library_batch', {
          schoolId,
          rows: libraryPreview.filter((r) => r.status !== 'error').map((r) => r.data),
          duplicateMode,
        });
      }

      setLastReport(report);
      await loadModuleContext();
      window.dispatchEvent(new Event('orion:sync-completed'));

      let extraDetails = '';
      if (
        selectedModule === 'classes' &&
        ((report.sections_created ?? 0) > 0 ||
          (report.levels_created ?? 0) > 0 ||
          (report.series_created ?? 0) > 0)
      ) {
        extraDetails = ` (${report.sections_created ?? 0} section(s), ${report.levels_created ?? 0} niveau(x), ${report.series_created ?? 0} série(s) créés automatiquement)`;
      } else if (selectedModule === 'subjects' && (report.subjects_created ?? 0) > 0) {
        extraDetails = ` (${report.subjects_created} matière(s) ajoutée(s) au catalogue)`;
      } else if (selectedModule === 'students' && (report.enrollments_created ?? 0) > 0) {
        extraDetails = ` (${report.enrollments_created} inscription(s) créée(s))`;
      } else if (
        selectedModule === 'library' &&
        ((report.categories_created ?? 0) > 0 || (report.copies_created ?? 0) > 0)
      ) {
        extraDetails = ` (${report.categories_created ?? 0} catégorie(s), ${report.copies_created ?? 0} exemplaire(s) créé(s))`;
      }

      setBanner({
        type: report.errors.length > 0 && report.created + report.updated === 0 ? 'error' : 'success',
        text: `Import terminé : ${report.created} créé(s), ${report.updated} mis à jour, ${report.skipped} ignoré(s)${extraDetails}.`,
      });
    } catch (err: any) {
      setBanner({
        type: 'error',
        text: `Échec de l'import : ${err?.message || String(err)}`,
      });
    } finally {
      setBusyAction(null);
    }
  };

  const handleDownloadErrors = async () => {
    const erroredEntries = activePreview.filter((r) => r.status === 'error');
    if (erroredEntries.length === 0) return;
    try {
      const b64 = buildErrorReportBase64(selectedModule, erroredEntries);
      const saved = await saveExcelFile(`Erreurs_Import_${selectedModule}.xlsx`, b64);
      setBanner({
        type: 'success',
        text: `Rapport des lignes en erreur enregistré : ${saved}`,
      });
    } catch (err: any) {
      setBanner({
        type: 'error',
        text: `Erreur export des erreurs : ${err?.message || String(err)}`,
      });
    }
  };

  return (
    <div className="space-y-5 animate-in fade-in duration-200">
      {/* En-tête épuré + sélecteur de module */}
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-[16px] font-semibold text-[#37352f] tracking-tight">
            Import &amp; Export Excel
          </h2>
          <p className="text-[12.5px] text-[#787774] mt-0.5">
            Préparez vos données depuis un modèle Excel ou exportez celles de l&apos;établissement.
          </p>
        </div>

        <div className="flex items-center gap-2.5 self-start sm:self-auto">
          <div className="inline-flex flex-wrap items-center p-1 rounded-xl bg-[#efeee9] border border-[#e5e3dc] gap-0.5">
            {(
              [
                { key: 'staff', label: 'Personnel', count: staffData.length, icon: UserCog },
                {
                  key: 'classes',
                  label: 'Classes',
                  count: selectedYear ? classesData.length : '—',
                  icon: Layers,
                },
                {
                  key: 'subjects',
                  label: 'Matières',
                  count: selectedYear ? classSubjectsData.length : '—',
                  icon: BookOpen,
                },
                {
                  key: 'students',
                  label: 'Élèves',
                  count: selectedYear ? studentsData.length : '—',
                  icon: GraduationCap,
                },
                {
                  key: 'fees',
                  label: 'Tarifs',
                  count: selectedYear ? feesData.length : '—',
                  icon: Receipt,
                },
                {
                  key: 'library',
                  label: 'Bibliothèque',
                  count: libraryBooksData.length,
                  icon: BookMarked,
                },
              ] as const
            ).map(({ key, label, count, icon: Icon }) => (
              <button
                key={key}
                type="button"
                onClick={() => handleModuleChange(key)}
                className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-[12.5px] font-medium transition-all cursor-pointer ${
                  selectedModule === key
                    ? 'bg-white text-[#37352f] shadow-sm'
                    : 'text-[#787774] hover:text-[#37352f]'
                }`}
              >
                <Icon size={14} className={selectedModule === key ? 'text-[#2383e2]' : ''} />
                {label}
                <span className="text-[11px] text-[#787774] font-normal">({count})</span>
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={() => void loadModuleContext()}
            disabled={loadingContext}
            title="Actualiser les compteurs"
            className="p-2 rounded-lg border border-[#e9e8e4] bg-white text-[#787774] hover:text-[#37352f] hover:bg-[#fbfbfa] transition-colors cursor-pointer"
          >
            <RefreshCw size={14} className={loadingContext ? 'animate-spin' : ''} />
          </button>
        </div>
      </div>

      {/* Notification résultat / erreur */}
      {banner && (
        <div
          className={`px-4 py-3 rounded-xl border text-[13px] flex items-center justify-between gap-3 ${
            banner.type === 'success'
              ? 'bg-[#f6fbf7] border-[#d1ebd7] text-[#2e7d32]'
              : 'bg-[#fff5f5] border-[#fecaca] text-[#b91c1c]'
          }`}
        >
          <div className="flex items-center gap-2.5 min-w-0">
            {banner.type === 'success' ? (
              <CheckCircle2 size={16} className="flex-shrink-0" />
            ) : (
              <AlertCircle size={16} className="flex-shrink-0" />
            )}
            <span className="break-all">{banner.text}</span>
          </div>
          <button
            type="button"
            onClick={() => setBanner(null)}
            className="text-[11.5px] opacity-70 hover:opacity-100 flex-shrink-0 cursor-pointer"
          >
            Fermer
          </button>
        </div>
      )}

      {/* 1. Modèle & Export (ligne unique claire) */}
      <div className="bg-white rounded-xl border border-[#e9e8e4] px-5 py-4 shadow-[0_1px_2px_rgba(15,15,15,0.02)] flex flex-col md:flex-row md:items-center md:justify-between gap-4">
        <div className="space-y-0.5">
          <div className="text-[13.5px] font-semibold text-[#37352f]">
            {MODULE_META[selectedModule].requiresYear
              ? `1. Modèle et export — ${MODULE_META[selectedModule].titlePrefix} (${
                  selectedYear ? selectedYear.name : 'aucune année sélectionnée'
                })`
              : `1. Modèle et export — ${MODULE_META[selectedModule].titlePrefix}`}
          </div>
          <p className="text-[12px] text-[#787774]">
            {MODULE_META[selectedModule].description}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5 flex-shrink-0">
          <button
            type="button"
            onClick={handleDownloadTemplate}
            disabled={busyAction !== null}
            className="bg-[#2383e2] hover:bg-[#1a73e8] text-white px-3.5 py-2 rounded-lg text-[12.5px] font-medium flex items-center gap-2 transition-colors disabled:opacity-50 cursor-pointer"
          >
            <Download size={14} />
            {busyAction === 'template' ? 'Génération...' : 'Télécharger le modèle'}
          </button>

          <button
            type="button"
            onClick={handleExportCurrent}
            disabled={busyAction !== null}
            className="bg-white hover:bg-[#fbfbfa] text-[#37352f] border border-[#e3e2de] px-3.5 py-2 rounded-lg text-[12.5px] font-medium flex items-center gap-2 transition-colors disabled:opacity-50 cursor-pointer"
          >
            <FileSpreadsheet size={14} className="text-[#2e7d32]" />
            {busyAction === 'export' ? 'Export...' : 'Exporter les données'}
          </button>
        </div>
      </div>

      {/* 2. Importer un fichier Excel */}
      <div className="bg-white rounded-xl border border-[#e9e8e4] p-5 shadow-[0_1px_2px_rgba(15,15,15,0.02)] space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
          <div>
            <h3 className="text-[13.5px] font-semibold text-[#37352f]">
              2. Importer un fichier Excel complété
            </h3>
            <p className="text-[12px] text-[#787774] mt-0.5">
              Vérifiez l&apos;aperçu avant de confirmer l&apos;enregistrement dans Orion.
            </p>
          </div>

          <div className="flex items-center gap-2 flex-shrink-0">
            <span className="text-[12px] text-[#787774]">En cas de doublon :</span>
            <select
              value={duplicateMode}
              onChange={(e) => setDuplicateMode(e.target.value as DuplicateMode)}
              className="px-2.5 py-1.5 rounded-lg border border-[#e3e2de] bg-[#fbfbfa] text-[12.5px] text-[#37352f] outline-none focus:border-[#2383e2]"
            >
              <option value="skip">Ignorer</option>
              <option value="update">Mettre à jour</option>
            </select>
          </div>
        </div>

        <input
          ref={fileInputRef}
          type="file"
          accept=".xlsx,.xls,.csv"
          onChange={(e) => void handleFilePicked(e.target.files?.[0])}
          className="hidden"
        />

        {!fileName ? (
          <div
            onClick={() => fileInputRef.current?.click()}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              void handleFilePicked(e.dataTransfer.files?.[0]);
            }}
            className="rounded-xl border border-dashed border-[#d8d6cf] hover:border-[#2383e2] bg-[#fbfbfa] hover:bg-[#f4f8fe]/50 py-10 px-6 flex flex-col items-center justify-center text-center gap-2 cursor-pointer transition-all"
          >
            <div className="w-10 h-10 rounded-full bg-white border border-[#e9e8e4] flex items-center justify-center shadow-xs">
              <Upload size={18} className="text-[#2383e2]" />
            </div>
            <div className="text-[13px] font-medium text-[#37352f]">
              Cliquez pour choisir un fichier (.xlsx, .xls, .csv) ou déposez-le ici
            </div>
            <div className="text-[11.5px] text-[#787774]">
              La ligne « EXEMPLE - ... » incluse dans le modèle est ignorée automatiquement.
            </div>
          </div>
        ) : (
          <div className="rounded-xl border border-[#e9e8e4] bg-[#fbfbfa] px-4 py-3 flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5 min-w-0">
              <FileSpreadsheet size={16} className="text-[#2383e2] flex-shrink-0" />
              <span className="text-[13px] font-medium text-[#37352f] truncate">{fileName}</span>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                className="px-3 py-1 rounded-lg border border-[#e3e2de] bg-white text-[12px] font-medium text-[#37352f] hover:bg-[#f6f6f4] cursor-pointer"
              >
                Changer de fichier
              </button>
              <button
                type="button"
                onClick={resetImportState}
                className="px-3 py-1 rounded-lg text-[12px] text-[#787774] hover:text-[#b91c1c] cursor-pointer"
              >
                Effacer
              </button>
            </div>
          </div>
        )}

        {activePreview.length > 0 && (
          <div className="space-y-3 pt-1">
            {/* Barre de résumé & validation */}
            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
                <button
                  type="button"
                  onClick={() => setFilterStatus('all')}
                  className={`px-2.5 py-1 rounded-lg border cursor-pointer transition-colors ${
                    filterStatus === 'all'
                      ? 'bg-[#37352f] text-white border-[#37352f]'
                      : 'bg-white text-[#37352f] border-[#e3e2de] hover:bg-[#fbfbfa]'
                  }`}
                >
                  Tout ({activePreview.length})
                </button>
                <button
                  type="button"
                  onClick={() => setFilterStatus('valid')}
                  className={`px-2.5 py-1 rounded-lg border cursor-pointer transition-colors ${
                    filterStatus === 'valid'
                      ? 'bg-[#2e7d32] text-white border-[#2e7d32]'
                      : 'bg-[#f6fbf7] text-[#2e7d32] border-[#d1ebd7]'
                  }`}
                >
                  Valides ({createCount} création · {updateCount} MAJ)
                </button>
                <button
                  type="button"
                  onClick={() => setFilterStatus('error')}
                  className={`px-2.5 py-1 rounded-lg border cursor-pointer transition-colors ${
                    filterStatus === 'error'
                      ? 'bg-[#b91c1c] text-white border-[#b91c1c]'
                      : 'bg-[#fff5f5] text-[#b91c1c] border-[#fecaca]'
                  }`}
                >
                  Erreurs ({errorCount})
                </button>
              </div>

              <div className="flex items-center gap-2">
                {errorCount > 0 && (
                  <button
                    type="button"
                    onClick={handleDownloadErrors}
                    className="px-3 py-1.5 rounded-lg border border-[#fecaca] bg-[#fff5f5] text-[#b91c1c] text-[12px] font-medium hover:bg-[#fee2e2] transition-colors cursor-pointer"
                  >
                    Télécharger les erreurs
                  </button>
                )}
                <button
                  type="button"
                  onClick={handleRunImport}
                  disabled={busyAction !== null || validCount === 0}
                  className="bg-[#059669] hover:bg-[#047857] text-white px-4 py-1.5 rounded-lg text-[13px] font-semibold flex items-center gap-2 transition-colors disabled:opacity-50 cursor-pointer"
                >
                  <CheckCircle2 size={14} />
                  {busyAction === 'import'
                    ? 'Importation...'
                    : `Importer (${validCount})`}
                </button>
              </div>
            </div>

            {/* Tableau d'aperçu aéré */}
            <div className="max-h-80 overflow-auto border border-[#e9e8e4] rounded-xl">
              <table className="w-full text-left text-[12.5px]">
                <thead className="bg-[#fbfbfa] border-b border-[#e9e8e4] text-[#787774] sticky top-0">
                  <tr>
                    <th className="px-3.5 py-2.5 font-medium w-16">#</th>
                    <th className="px-3.5 py-2.5 font-medium w-32">Action</th>
                    {selectedModule === 'staff' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">Matricule</th>
                        <th className="px-3.5 py-2.5 font-medium">Nom &amp; Prénoms</th>
                        <th className="px-3.5 py-2.5 font-medium">Fonction</th>
                        <th className="px-3.5 py-2.5 font-medium">Contact</th>
                      </>
                    )}
                    {selectedModule === 'classes' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">Classe</th>
                        <th className="px-3.5 py-2.5 font-medium">Section</th>
                        <th className="px-3.5 py-2.5 font-medium">Niveau / Série</th>
                        <th className="px-3.5 py-2.5 font-medium">Titulaire</th>
                      </>
                    )}
                    {selectedModule === 'subjects' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">Code</th>
                        <th className="px-3.5 py-2.5 font-medium">Matière</th>
                        <th className="px-3.5 py-2.5 font-medium">Classe</th>
                        <th className="px-3.5 py-2.5 font-medium">Coef · Professeur</th>
                      </>
                    )}
                    {selectedModule === 'students' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">Matricule</th>
                        <th className="px-3.5 py-2.5 font-medium">Nom &amp; Prénoms</th>
                        <th className="px-3.5 py-2.5 font-medium">Sexe · Naissance</th>
                        <th className="px-3.5 py-2.5 font-medium">Classe</th>
                      </>
                    )}
                    {selectedModule === 'fees' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">Libellé</th>
                        <th className="px-3.5 py-2.5 font-medium">Montant</th>
                        <th className="px-3.5 py-2.5 font-medium">Portée / Cible</th>
                        <th className="px-3.5 py-2.5 font-medium">Échéance</th>
                      </>
                    )}
                    {selectedModule === 'library' && (
                      <>
                        <th className="px-3.5 py-2.5 font-medium">ISBN</th>
                        <th className="px-3.5 py-2.5 font-medium">Titre</th>
                        <th className="px-3.5 py-2.5 font-medium">Auteur · Catégorie</th>
                        <th className="px-3.5 py-2.5 font-medium">Exemplaires</th>
                      </>
                    )}
                    <th className="px-3.5 py-2.5 font-medium">Détail</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#f1f1ef]">
                  {visiblePreview.slice(0, 150).map((entry) => (
                    <tr key={entry.rowNumber} className="hover:bg-[#fbfbfa]">
                      <td className="px-3.5 py-2.5 font-mono text-[11.5px] text-[#787774]">
                        {entry.rowNumber}
                      </td>
                      <td className="px-3.5 py-2.5">
                        {entry.status === 'create' && (
                          <span className="inline-flex items-center px-2 py-0.5 rounded-full text-[11.5px] bg-[#edf7ed] text-[#2e7d32] font-medium">
                            Créer
                          </span>
                        )}
                        {entry.status === 'update' && (
                          <span className="inline-flex items-center px-2 py-0.5 rounded-full text-[11.5px] bg-[#eff6ff] text-[#1d4ed8] font-medium">
                            {duplicateMode === 'update' ? 'Mettre à jour' : 'Ignorer'}
                          </span>
                        )}
                        {entry.status === 'error' && (
                          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11.5px] bg-[#fee2e2] text-[#b91c1c] font-medium">
                            <XCircle size={11} /> Erreur
                          </span>
                        )}
                      </td>
                      {selectedModule === 'staff' &&
                        (() => {
                          const s = (entry as PreviewEntry<StaffImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-mono text-[12px] text-[#787774]">
                                {s.matricule || 'Auto'}
                              </td>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {s.nom} {s.prenoms}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {s.fonction || s.type_personnel || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {s.email || s.telephone_principal || '—'}
                              </td>
                            </>
                          );
                        })()}
                      {selectedModule === 'classes' &&
                        (() => {
                          const c = (entry as PreviewEntry<ClassImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {c.name || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {c.section_name || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {[c.level_name, c.series_name].filter(Boolean).join(' · ') || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {c.homeroom_teacher_ref || '—'}
                              </td>
                            </>
                          );
                        })()}
                      {selectedModule === 'subjects' &&
                        (() => {
                          const sub = (entry as PreviewEntry<SubjectImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-mono text-[12px] text-[#787774]">
                                {sub.subject_code || 'Auto'}
                              </td>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {sub.subject_name || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {sub.class_name || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {sub.coefficient} · {sub.teacher_ref || 'Sans prof'}
                              </td>
                            </>
                          );
                        })()}
                      {selectedModule === 'students' &&
                        (() => {
                          const st = (entry as PreviewEntry<StudentImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-mono text-[12px] text-[#787774]">
                                {st.matricule || 'Auto'}
                              </td>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {st.last_name} {st.first_name}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {[st.gender, st.birth_date].filter(Boolean).join(' · ') || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {st.class_name || '—'}
                              </td>
                            </>
                          );
                        })()}
                      {selectedModule === 'fees' &&
                        (() => {
                          const f = (entry as PreviewEntry<FeeImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {f.name || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 font-mono text-[12px] text-[#37352f]">
                                {f.amount > 0 ? `${f.amount.toLocaleString('fr-FR')} F` : '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {f.applies_to === 'CLASS'
                                  ? `Classe : ${f.class_name || '—'}`
                                  : f.applies_to === 'LEVEL'
                                    ? `Niveau : ${f.level || '—'}`
                                    : 'Toute l’école'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {f.due_date || '—'}
                              </td>
                            </>
                          );
                        })()}
                      {selectedModule === 'library' &&
                        (() => {
                          const b = (entry as PreviewEntry<LibraryBookImportRow>).data;
                          return (
                            <>
                              <td className="px-3.5 py-2.5 font-mono text-[12px] text-[#787774]">
                                {b.isbn || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 font-medium text-[#37352f]">
                                {b.title || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {[b.author, b.category_name].filter(Boolean).join(' · ') || '—'}
                              </td>
                              <td className="px-3.5 py-2.5 text-[#787774]">
                                {b.copies_count} ex.
                              </td>
                            </>
                          );
                        })()}
                      <td className="px-3.5 py-2.5 text-[12px] text-[#787774]">
                        {entry.errors.length > 0 ? (
                          <span className="text-[#b91c1c]">{entry.errors.join(' ; ')}</span>
                        ) : entry.matchHint ? (
                          <span>Existant : {entry.matchHint}</span>
                        ) : (
                          <span>Prêt</span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {visiblePreview.length > 150 && (
                <div className="px-3.5 py-2 text-[11.5px] text-[#787774] bg-[#fbfbfa] border-t border-[#e9e8e4]">
                  Aperçu limité aux 150 premières lignes sur {visiblePreview.length} (toutes les lignes valides seront importées).
                </div>
              )}
            </div>
          </div>
        )}

        {lastReport && lastReport.errors.length > 0 && (
          <div className="p-3.5 rounded-xl bg-[#fff8f5] border border-[#fed7aa] text-[12px] text-[#9a3412] space-y-1">
            <p className="font-semibold">Erreurs signalées pendant l&apos;enregistrement :</p>
            {lastReport.errors.slice(0, 10).map((e, idx) => (
              <div key={idx}>
                Ligne {e.row_number} ({e.label}) : {e.reason}
              </div>
            ))}
          </div>
        )}
      </div>

      {confirmDialog && createPortal(
        <div className="absolute inset-0 z-[100] flex items-center justify-center bg-slate-950/40 backdrop-blur-sm p-4 animate-in fade-in duration-150">
          <div className="w-full max-w-sm rounded-2xl bg-white border border-[#e9e8e4] shadow-xl p-5 space-y-4">
            <div className="flex items-start gap-3">
              <div className="w-9 h-9 rounded-full bg-[#eff6ff] text-[#2383e2] flex items-center justify-center flex-shrink-0">
                {confirmDialog.kind === 'template' ? (
                  <Download size={18} />
                ) : (
                  <FileSpreadsheet size={18} />
                )}
              </div>
              <div className="space-y-1">
                <h3 className="text-[14px] font-semibold text-[#37352f]">
                  {confirmDialog.kind === 'template'
                    ? 'Télécharger le modèle ?'
                    : 'Exporter les données ?'}
                </h3>
                <p className="text-[12.5px] text-[#787774]">
                  {confirmDialog.kind === 'template'
                    ? 'Un fichier modèle Excel prêt à compléter sera généré et téléchargé.'
                    : `Les données ${MODULE_META[selectedModule].exportTargetLabel} de l'établissement seront exportées dans un fichier Excel.`}
                </p>
              </div>
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setConfirmDialog(null)}
                className="px-3.5 py-2 rounded-lg text-[12.5px] font-medium text-[#787774] hover:bg-[#f6f6f4] transition-colors cursor-pointer"
              >
                Annuler
              </button>
              <button
                type="button"
                onClick={() => void handleConfirmAction()}
                className="bg-[#2383e2] hover:bg-[#1a73e8] text-white px-4 py-2 rounded-lg text-[12.5px] font-medium transition-colors cursor-pointer"
              >
                OK
              </button>
            </div>
          </div>
        </div>,
        modalContainer,
      )}

      {notifyDialog && createPortal(
        <div className="absolute inset-0 z-[100] flex items-center justify-center bg-slate-950/40 backdrop-blur-sm p-4 animate-in fade-in duration-150">
          <div className="w-full max-w-sm rounded-2xl bg-white border border-[#e9e8e4] shadow-xl p-5 space-y-4">
            <div className="flex items-start gap-3">
              <div
                className={`w-9 h-9 rounded-full flex items-center justify-center flex-shrink-0 ${
                  notifyDialog.type === 'success'
                    ? 'bg-[#edf7ed] text-[#2e7d32]'
                    : 'bg-[#fee2e2] text-[#b91c1c]'
                }`}
              >
                {notifyDialog.type === 'success' ? (
                  <CheckCircle2 size={18} />
                ) : (
                  <AlertCircle size={18} />
                )}
              </div>
              <div className="space-y-1 min-w-0">
                <h3 className="text-[14px] font-semibold text-[#37352f]">
                  {notifyDialog.title}
                </h3>
                <p className="text-[12.5px] text-[#787774] break-all">
                  {notifyDialog.message}
                </p>
              </div>
            </div>
            <div className="flex justify-end">
              <button
                type="button"
                onClick={() => setNotifyDialog(null)}
                className="bg-[#2383e2] hover:bg-[#1a73e8] text-white px-4 py-2 rounded-lg text-[12.5px] font-medium transition-colors cursor-pointer"
              >
                OK
              </button>
            </div>
          </div>
        </div>,
        modalContainer,
      )}
    </div>
  );
}
