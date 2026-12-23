import { invoke } from '@tauri-apps/api/core';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  Bell,
  BookOpen,
  CalendarDays,
  ChevronRight,
  GraduationCap,
  Mars,
  MonitorSmartphone,
  RefreshCw,
  ShieldCheck,
  UserRound,
  Users,
  Venus,
  Wifi,
  WifiOff,
} from 'lucide-react';

import { useNetwork } from '../hooks/useNetwork';
import { useAuth } from '../contexts/AuthContext';
import { useYear } from '../contexts/YearContext';
import { hasAnyRole } from '../lib/rbac';
import {
  TIMETABLE_SLOT_DEFS,
  buildDashboardDonutMetric,
  formatCurrencyCompact,
  formatMonthYearFr,
  getCurrentSchoolWeek,
  getTimetableBlockStyle,
  jsDayToSchoolDayIndex,
} from '../lib/dashboardMetrics';

interface DeviceInfo {
  identifier: string;
  name: string;
  platform: string;
}

interface SyncStatus {
  engine_status: string;
  pending_count: number;
  failed_count: number;
  conflict_count: number;
  inbox_pending: number;
  last_error: string | null;
}

interface SchoolStats {
  total_students: number;
  girls: number;
  boys: number;
  total_staff: number;
  teachers: number;
}

interface UserProfile {
  first_name: string | null;
  last_name: string | null;
  email: string | null;
  phone: string | null;
  roles: string[];
  staff_id: string | null;
  fonction: string | null;
  matricule: string | null;
  photo: string | null;
  school_name: string | null;
}

interface DashboardClass {
  id: string;
  name: string;
  level?: string | null;
  homeroom_teacher_id?: string | null;
}

interface DashboardSubject {
  id: string;
  name: string;
  code: string;
  color?: string | null;
}

interface DashboardClassSubject {
  id: string;
  class_id: string;
  subject_id: string;
  teacher_id?: string | null;
}

interface DashboardGradingPeriod {
  id: string;
  name: string;
  is_active: boolean;
}

interface TimetableSlot {
  id: string;
  class_id: string;
  day_of_week: number;
  slot_index: number;
  subject_id: string | null;
  subject_code: string | null;
  subject_name: string | null;
}

interface ClassFinancialStat {
  class_id?: string | null;
  class_name: string;
  student_count: number;
  total_due: number;
  total_paid: number;
  remaining_balance: number;
}

interface FinancialDashboardSummary {
  total_due: number;
  total_paid: number;
  remaining_balance: number;
  recovery_rate: number;
  student_count: number;
  settled_count: number;
  partial_count: number;
  unpaid_count: number;
  by_class: ClassFinancialStat[];
}

interface LibraryDashboardSummary {
  total_books: number;
  available_copies: number;
  active_loans: number;
  overdue_loans: number;
  pending_reservations: number;
}

function TopStatCard({
  icon: Icon,
  label,
  value,
  iconBg,
  iconColor,
  valueColor,
  subText,
  onClick,
}: {
  icon: typeof Users;
  label: string;
  value: number | string;
  iconBg: string;
  iconColor: string;
  valueColor: string;
  subText?: string;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={!onClick}
      className={`w-full text-left bg-white rounded-2xl px-5 py-4 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)] flex items-center gap-4 transition-all ${
        onClick ? 'hover:border-slate-200 hover:shadow-[0_4px_16px_rgba(15,23,42,0.05)] cursor-pointer' : 'cursor-default'
      }`}
    >
      <div className={`w-12 h-12 rounded-2xl flex items-center justify-center shrink-0 ${iconBg}`}>
        <Icon size={22} className={iconColor} strokeWidth={1.85} />
      </div>
      <div className="min-w-0">
        <p className="text-[12.5px] font-medium text-slate-500 truncate">{label}</p>
        <div className="flex items-baseline gap-2 mt-0.5">
          <span className={`text-[28px] font-bold leading-none tracking-tight ${valueColor}`}>
            {value}
          </span>
          {subText && (
            <span className="text-[11px] text-slate-400 truncate">{subText}</span>
          )}
        </div>
      </div>
    </button>
  );
}

function DashboardDonut({
  primaryPercent,
  primaryColor = '#4dc9e0',
  trackColor = '#e2e8f0',
}: {
  primaryPercent: number;
  primaryColor?: string;
  trackColor?: string;
}) {
  const clamped = Math.max(0, Math.min(100, primaryPercent));
  const radius = 40;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = circumference - (clamped / 100) * circumference;

  return (
    <div className="relative w-28 h-28 flex items-center justify-center mx-auto">
      <svg viewBox="0 0 100 100" className="w-full h-full -rotate-90">
        <circle
          cx="50"
          cy="50"
          r={radius}
          fill="none"
          stroke={trackColor}
          strokeWidth="15"
        />
        <circle
          cx="50"
          cy="50"
          r={radius}
          fill="none"
          stroke={primaryColor}
          strokeWidth="15"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={dashOffset}
          className="transition-all duration-500"
        />
      </svg>
      <span className="absolute text-[15px] font-bold text-slate-800">{clamped}%</span>
    </div>
  );
}

export default function Dashboard() {
  const navigate = useNavigate();
  const isOnline = useNetwork();
  const { schoolId, user, roles } = useAuth();
  const { selectedYear } = useYear();

  const [deviceInfo, setDeviceInfo] = useState<DeviceInfo | null>(null);
  const [deviceRegStatus, setDeviceRegStatus] = useState<string>('Vérification...');
  const [syncStatus, setSyncStatus] = useState<SyncStatus | null>(null);
  const [stats, setStats] = useState<SchoolStats | null>(null);
  const [profile, setProfile] = useState<UserProfile | null>(null);

  const [classesList, setClassesList] = useState<DashboardClass[]>([]);
  const [selectedClassId, setSelectedClassId] = useState<string>('');
  const [subjectsList, setSubjectsList] = useState<DashboardSubject[]>([]);
  const [classSubjects, setClassSubjects] = useState<DashboardClassSubject[]>([]);
  const [gradingPeriods, setGradingPeriods] = useState<DashboardGradingPeriod[]>([]);
  const [timetableSlots, setTimetableSlots] = useState<TimetableSlot[]>([]);
  const [financeSummary, setFinanceSummary] = useState<FinancialDashboardSummary | null>(null);
  const [librarySummary, setLibrarySummary] = useState<LibraryDashboardSummary | null>(null);

  const [viewMode, setViewMode] = useState<'week' | 'day'>('week');
  const [selectedCalDay, setSelectedCalDay] = useState<number>(() =>
    jsDayToSchoolDayIndex(new Date()),
  );
  const [showAlertsMenu, setShowAlertsMenu] = useState(false);

  const canPedagogy = hasAnyRole(roles, ['DIRECTION', 'SECRETAIRE', 'PROFESSEUR']);
  const canTimetable = hasAnyRole(roles, ['DIRECTION', 'SECRETAIRE', 'PROFESSEUR']);
  const canFinance = hasAnyRole(roles, ['DIRECTION', 'COMPTABLE']);
  const canLibrary = hasAnyRole(roles, ['DIRECTION', 'SECRETAIRE', 'PROFESSEUR']);
  const canSyncCenter = hasAnyRole(roles, ['DIRECTION']);
  const canManageClasses = hasAnyRole(roles, ['DIRECTION', 'SECRETAIRE']);
  const canViewStudents = hasAnyRole(roles, ['DIRECTION', 'SECRETAIRE', 'COMPTABLE']);
  const canViewStaff = hasAnyRole(roles, ['DIRECTION']);

  const refreshSync = useCallback(() => {
    invoke('get_sync_status')
      .then((res) => setSyncStatus(res as SyncStatus))
      .catch(console.error);
  }, []);

  useEffect(() => {
    invoke('get_device_info')
      .then((res) => {
        setDeviceInfo(res as DeviceInfo);
        return invoke('register_device', { schoolId: null });
      })
      .then((status) => setDeviceRegStatus(status as string))
      .catch((err) => setDeviceRegStatus(`Erreur: ${err}`));

    refreshSync();
  }, [refreshSync]);

  const yearId = selectedYear?.id ?? '';
  const userId = user?.id ?? '';

  const loadDashboardData = useCallback(async () => {
    if (!schoolId) return;

    if (userId) {
      invoke<UserProfile>('get_current_user_profile', { userId, schoolId })
        .then(setProfile)
        .catch(() => setProfile(null));
    }

    if (canLibrary) {
      invoke<LibraryDashboardSummary>('get_library_dashboard', { schoolId })
        .then(setLibrarySummary)
        .catch(() => setLibrarySummary(null));
    } else {
      setLibrarySummary(null);
    }

    if (!yearId) {
      setStats(null);
      setClassesList([]);
      setClassSubjects([]);
      setGradingPeriods([]);
      setFinanceSummary(null);
      return;
    }

    const [statsRes, classesRes, subjectsRes, csRes, periodsRes, finRes] = await Promise.all([
      invoke<SchoolStats>('get_school_dashboard_stats', {
        schoolId,
        academicYearId: yearId,
      }).catch(() => null),
      invoke<DashboardClass[]>('get_classes', {
        schoolId,
        academicYearId: yearId,
      }).catch(() => []),
      invoke<DashboardSubject[]>('get_subjects', { schoolId }).catch(() => []),
      canPedagogy
        ? invoke<DashboardClassSubject[]>('get_all_class_subjects', {
            schoolId,
            academicYearId: yearId,
          }).catch(() => [])
        : Promise.resolve([]),
      canPedagogy
        ? invoke<DashboardGradingPeriod[]>('get_grading_periods', {
            schoolId,
            academicYearId: yearId,
            classId: null,
          }).catch(() => [])
        : Promise.resolve([]),
      canFinance
        ? invoke<FinancialDashboardSummary>('get_financial_dashboard', {
            schoolId,
            academicYearId: yearId,
          }).catch(() => null)
        : Promise.resolve(null),
    ]);

    setStats(statsRes);
    setClassesList(classesRes);
    setSubjectsList(subjectsRes);
    setClassSubjects(csRes);
    setGradingPeriods(periodsRes);
    setFinanceSummary(finRes);

    setSelectedClassId((prev) => {
      if (prev && classesRes.some((c) => c.id === prev)) return prev;
      return classesRes[0]?.id ?? '';
    });
  }, [schoolId, yearId, userId, canPedagogy, canFinance, canLibrary]);

  useEffect(() => {
    void loadDashboardData();
  }, [loadDashboardData]);

  const loadTimetable = useCallback(() => {
    if (!schoolId || !yearId || !selectedClassId || !canTimetable) {
      setTimetableSlots([]);
      return;
    }
    invoke<TimetableSlot[]>('get_timetable', {
      schoolId,
      academicYearId: yearId,
      classId: selectedClassId,
    })
      .then(setTimetableSlots)
      .catch(() => setTimetableSlots([]));
  }, [schoolId, yearId, selectedClassId, canTimetable]);

  useEffect(() => {
    loadTimetable();
  }, [loadTimetable]);

  useEffect(() => {
    const onRefresh = () => {
      refreshSync();
      void loadDashboardData();
      loadTimetable();
    };
    window.addEventListener('orion:sync-completed', onRefresh);
    window.addEventListener('orion:license-validated', onRefresh);
    window.addEventListener('orion:school-changed', onRefresh);
    return () => {
      window.removeEventListener('orion:sync-completed', onRefresh);
      window.removeEventListener('orion:license-validated', onRefresh);
      window.removeEventListener('orion:school-changed', onRefresh);
    };
  }, [loadDashboardData, loadTimetable, refreshSync]);

  const show = (v: number | undefined) => (v === undefined ? '—' : v);

  const firstName = profile?.first_name ?? (user?.user_metadata as any)?.first_name ?? '';
  const lastName = profile?.last_name ?? (user?.user_metadata as any)?.last_name ?? '';
  const greetingName = firstName || lastName || 'Utilisateur';
  const fullName = [firstName, lastName].filter(Boolean).join(' ').trim() || 'Utilisateur';
  const initials = fullName
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w.charAt(0).toUpperCase())
    .join('');
  const avatarUrl = profile?.photo || (user?.user_metadata as any)?.avatar_url || null;
  const roleLabel = profile?.roles?.length ? profile.roles.join(' · ') : roles[0] ?? '—';

  const currentMonthYear = useMemo(() => formatMonthYearFr(new Date()), []);
  const schoolWeek = useMemo(() => getCurrentSchoolWeek(new Date()), []);

  // timetable_slots stocke day_of_week en 1..6 (1 = Lundi .. 6 = Samedi),
  // alors que schoolWeek / selectedCalDay utilisent 0..6 (0 = Lundi .. 6 = Dimanche).
  const slotsByKey = useMemo(() => {
    const map = new Map<string, TimetableSlot>();
    for (const s of timetableSlots) {
      if ((s.subject_id || s.subject_name) && s.day_of_week >= 1 && s.day_of_week <= 6) {
        map.set(`${s.day_of_week - 1}_${s.slot_index}`, s);
      }
    }
    return map;
  }, [timetableSlots]);

  const daysWithCourses = useMemo(() => {
    const set = new Set<number>();
    for (const s of timetableSlots) {
      if ((s.subject_id || s.subject_name) && s.day_of_week >= 1 && s.day_of_week <= 6) {
        set.add(s.day_of_week - 1);
      }
    }
    return set;
  }, [timetableSlots]);

  const selectedDayCourses = useMemo(
    () =>
      TIMETABLE_SLOT_DEFS.map((def) => ({
        def,
        slot: slotsByKey.get(`${selectedCalDay}_${def.slotIndex}`),
      })).filter((item) => Boolean(item.slot)),
    [slotsByKey, selectedCalDay],
  );

  const assignedTeachersCount = useMemo(
    () => classSubjects.filter((cs) => Boolean(cs.teacher_id)).length,
    [classSubjects],
  );
  const unassignedTeachersCount = classSubjects.length - assignedTeachersCount;
  const activePeriodsCount = gradingPeriods.filter((p) => p.is_active).length;

  const classSubjectCountByClassId = useMemo(() => {
    const map = new Map<string, number>();
    for (const cs of classSubjects) {
      map.set(cs.class_id, (map.get(cs.class_id) ?? 0) + 1);
    }
    return map;
  }, [classSubjects]);

  const donutMetric = useMemo(
    () =>
      buildDashboardDonutMetric({
        totalDue: canFinance ? financeSummary?.total_due : 0,
        totalPaid: canFinance ? financeSummary?.total_paid : 0,
        girls: stats?.girls,
        boys: stats?.boys,
        totalStudents: stats?.total_students,
      }),
    [canFinance, financeSummary, stats],
  );

  const alertCount =
    (syncStatus?.failed_count ?? 0) +
    (syncStatus?.conflict_count ?? 0) +
    (librarySummary?.overdue_loans ?? 0) +
    (unassignedTeachersCount > 0 ? 1 : 0);

  return (
    <div className="min-h-full bg-[#f6f7fb] p-5 md:p-7">
      <div className="max-w-[1380px] mx-auto space-y-5">
        {/* ── En-tête minimaliste ───────────────────────────────────────────── */}
        <header className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h1 className="text-[22px] font-bold text-slate-900 tracking-tight">
              Bonjour, {greetingName} !
            </h1>
            <p className="text-[12.5px] text-slate-500 mt-0.5">
              {profile?.school_name ?? 'Orion Établissement'} · Année{' '}
              <span className="font-medium text-slate-700">
                {selectedYear?.name ?? 'non sélectionnée'}
              </span>
            </p>
          </div>

          <div className="flex items-center gap-2.5 flex-wrap">
            {/* Statut réseau & sync (conserve les compteurs SyncStatus réels) */}
            <button
              type="button"
              onClick={() => (canSyncCenter ? navigate('/sync') : refreshSync())}
              title={canSyncCenter ? 'Ouvrir le Centre de synchronisation' : 'Actualiser la synchronisation'}
              className="flex items-center gap-2 text-[12px] text-slate-600 bg-white px-3 py-2 rounded-xl border border-slate-200/80 shadow-xs hover:bg-slate-50 transition-colors cursor-pointer"
            >
              {isOnline ? (
                <Wifi size={14} className="text-emerald-500" />
              ) : (
                <WifiOff size={14} className="text-orange-500" />
              )}
              <span className="font-medium">{isOnline ? 'En ligne' : 'Hors ligne'}</span>
              {(syncStatus?.pending_count ?? 0) > 0 && (
                <span className="text-slate-400">· {syncStatus?.pending_count} en attente</span>
              )}
              {(syncStatus?.inbox_pending ?? 0) > 0 && (
                <span className="text-indigo-500">· {syncStatus?.inbox_pending} à appliquer</span>
              )}
              {(syncStatus?.failed_count ?? 0) > 0 && (
                <span className="text-red-500 font-medium">
                  · {syncStatus?.failed_count} erreur(s)
                </span>
              )}
              <RefreshCw size={12} className="text-slate-400 ml-0.5" />
            </button>

            {/* Cloche d'alertes réelles */}
            <div className="relative">
              <button
                type="button"
                onClick={() => setShowAlertsMenu((v) => !v)}
                className="relative p-2.5 rounded-xl bg-white border border-slate-200/80 text-slate-600 hover:text-slate-900 shadow-xs transition-colors cursor-pointer"
                title="Alertes et état du poste"
              >
                <Bell size={16} />
                {alertCount > 0 && (
                  <span className="absolute -top-1 -right-1 min-w-[18px] h-[18px] px-1 rounded-full bg-rose-500 text-white text-[10px] font-bold flex items-center justify-center">
                    {alertCount > 99 ? '99+' : alertCount}
                  </span>
                )}
              </button>

              {showAlertsMenu && (
                <div className="absolute right-0 mt-2 w-72 rounded-2xl bg-white border border-slate-200 shadow-xl p-3.5 z-40 space-y-2.5 text-[12px]">
                  <div className="flex items-center justify-between">
                    <span className="font-semibold text-slate-800">Alertes &amp; Poste</span>
                    <button
                      type="button"
                      onClick={() => setShowAlertsMenu(false)}
                      className="text-slate-400 hover:text-slate-600 text-[11px] cursor-pointer"
                    >
                      Fermer
                    </button>
                  </div>

                  {(syncStatus?.failed_count ?? 0) > 0 && (
                    <button
                      type="button"
                      onClick={() => {
                        setShowAlertsMenu(false);
                        if (canSyncCenter) navigate('/sync');
                      }}
                      className="w-full text-left p-2 rounded-lg bg-rose-50 text-rose-700 hover:bg-rose-100/70 transition-colors cursor-pointer"
                    >
                      {syncStatus?.failed_count} mutation(s) en erreur de sync
                    </button>
                  )}

                  {(librarySummary?.overdue_loans ?? 0) > 0 && (
                    <button
                      type="button"
                      onClick={() => {
                        setShowAlertsMenu(false);
                        navigate('/bibliotheque');
                      }}
                      className="w-full text-left p-2 rounded-lg bg-amber-50 text-amber-800 hover:bg-amber-100/70 transition-colors cursor-pointer"
                    >
                      {librarySummary?.overdue_loans} prêt(s) bibliothèque en retard
                    </button>
                  )}

                  {unassignedTeachersCount > 0 && canPedagogy && (
                    <button
                      type="button"
                      onClick={() => {
                        setShowAlertsMenu(false);
                        navigate('/pedagogie');
                      }}
                      className="w-full text-left p-2 rounded-lg bg-sky-50 text-sky-800 hover:bg-sky-100/70 transition-colors cursor-pointer"
                    >
                      {unassignedTeachersCount} matière(s) sans professeur assigné
                    </button>
                  )}

                  {alertCount === 0 && (
                    <p className="text-emerald-700 bg-emerald-50 rounded-lg p-2">
                      Aucune alerte bloquante.
                    </p>
                  )}

                  <div className="pt-2 border-t border-slate-100 text-[11px] text-slate-500 space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex items-center gap-1">
                        <MonitorSmartphone size={12} /> Poste
                      </span>
                      <span className="font-medium text-slate-700 truncate">
                        {deviceInfo?.name ?? 'Local'}
                      </span>
                    </div>
                    <div className="flex items-center gap-1 text-emerald-600">
                      <ShieldCheck size={12} />
                      <span className="truncate">{deviceRegStatus}</span>
                    </div>
                  </div>
                </div>
              )}
            </div>

            {/* Pilule Profil cliquable */}
            <button
              type="button"
              onClick={() => navigate('/account')}
              className="flex items-center gap-2.5 bg-white pl-1.5 pr-3 py-1.5 rounded-xl border border-slate-200/80 shadow-xs hover:bg-slate-50 transition-colors cursor-pointer"
            >
              <div className="w-7 h-7 rounded-lg overflow-hidden bg-gradient-to-br from-indigo-500 to-violet-600 flex items-center justify-center text-white text-[11px] font-bold shrink-0">
                {avatarUrl ? (
                  <img src={avatarUrl} alt={fullName} className="w-full h-full object-cover" />
                ) : (
                  initials || <UserRound size={14} />
                )}
              </div>
              <div className="text-left leading-tight hidden sm:block">
                <p className="text-[12px] font-semibold text-slate-800 max-w-[130px] truncate">
                  {fullName}
                </p>
                <p className="text-[10.5px] text-slate-400 truncate">{roleLabel}</p>
              </div>
            </button>
          </div>
        </header>

        {/* ── 1. Rangée supérieure : Statistiques demandées (Élèves, Filles, Garçons, Professeurs) ── */}
        <section className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          <TopStatCard
            icon={Users}
            label="Élèves inscrits"
            value={show(stats?.total_students)}
            iconBg="bg-rose-50"
            iconColor="text-rose-500"
            valueColor="text-rose-600"
            onClick={canViewStudents ? () => navigate('/students') : undefined}
          />
          <TopStatCard
            icon={Venus}
            label="Filles"
            value={show(stats?.girls)}
            iconBg="bg-pink-50"
            iconColor="text-pink-500"
            valueColor="text-pink-600"
            onClick={canViewStudents ? () => navigate('/students') : undefined}
          />
          <TopStatCard
            icon={Mars}
            label="Garçons"
            value={show(stats?.boys)}
            iconBg="bg-sky-50"
            iconColor="text-sky-500"
            valueColor="text-sky-600"
            onClick={canViewStudents ? () => navigate('/students') : undefined}
          />
          <TopStatCard
            icon={GraduationCap}
            label="Professeurs"
            value={show(stats?.teachers)}
            subText={stats?.total_staff !== undefined ? `sur ${stats.total_staff} pers.` : undefined}
            iconBg="bg-emerald-50"
            iconColor="text-emerald-600"
            valueColor="text-emerald-600"
            onClick={canViewStaff ? () => navigate('/personnel') : undefined}
          />
        </section>

        {/* ── 2. Grille Bento principale ────────────────────────────────────── */}
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-5 items-start">
          {/* Colonne principale gauche (8/12) */}
          <div className="lg:col-span-8 space-y-5">
            {/* Emploi du temps de la semaine */}
            <section className="bg-white rounded-2xl p-5 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)]">
              <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                <div className="flex items-center gap-3">
                  <h2 className="text-[17px] font-bold text-slate-900">{currentMonthYear}</h2>
                  {classesList.length > 0 && canTimetable && (
                    <select
                      value={selectedClassId}
                      onChange={(e) => setSelectedClassId(e.target.value)}
                      className="text-[12.5px] font-medium text-slate-700 bg-slate-50 border border-slate-200 rounded-lg px-2.5 py-1 outline-none focus:border-sky-400"
                    >
                      {classesList.map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.name}
                        </option>
                      ))}
                    </select>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  {canManageClasses && (
                    <button
                      type="button"
                      onClick={() => navigate('/classes')}
                      className="text-[12px] text-slate-500 hover:text-slate-800 px-2.5 py-1 rounded-lg hover:bg-slate-50 transition-colors cursor-pointer"
                    >
                      Gérer
                    </button>
                  )}
                  <div className="inline-flex items-center p-0.5 rounded-full bg-slate-100 border border-slate-200/70">
                    <button
                      type="button"
                      onClick={() => setViewMode('day')}
                      className={`px-3 py-1 rounded-full text-[11.5px] font-semibold transition-all cursor-pointer ${
                        viewMode === 'day'
                          ? 'bg-slate-900 text-white shadow-xs'
                          : 'text-slate-500 hover:text-slate-800'
                      }`}
                    >
                      Jour
                    </button>
                    <button
                      type="button"
                      onClick={() => setViewMode('week')}
                      className={`px-3 py-1 rounded-full text-[11.5px] font-semibold transition-all cursor-pointer ${
                        viewMode === 'week'
                          ? 'bg-slate-900 text-white shadow-xs'
                          : 'text-slate-500 hover:text-slate-800'
                      }`}
                    >
                      Semaine
                    </button>
                  </div>
                </div>
              </div>

              {!canTimetable ? (
                <div className="rounded-xl bg-slate-50 border border-slate-100 p-6 text-center text-[13px] text-slate-500">
                  Consultez la colonne de droite pour le suivi de recouvrement par classe.
                </div>
              ) : classesList.length === 0 ? (
                <div className="rounded-xl bg-slate-50 border border-dashed border-slate-200 p-8 text-center space-y-2">
                  <CalendarDays size={24} className="mx-auto text-slate-400" />
                  <p className="text-[13px] font-medium text-slate-700">
                    Aucune classe enregistrée sur l&apos;année active
                  </p>
                  {canManageClasses && (
                    <button
                      type="button"
                      onClick={() => navigate('/classes')}
                      className="text-[12px] font-semibold text-sky-600 hover:underline cursor-pointer"
                    >
                      Créer ou importer des classes →
                    </button>
                  )}
                </div>
              ) : viewMode === 'week' ? (
                <div className="overflow-x-auto">
                  <div className="min-w-[680px]">
                    {/* En-tête des jours */}
                    <div className="grid grid-cols-[54px_repeat(7,minmax(0,1fr))] gap-1.5 mb-2 items-center">
                      <div />
                      {schoolWeek.map((day) => (
                        <button
                          key={day.dayOfWeek}
                          type="button"
                          onClick={() => setSelectedCalDay(day.dayOfWeek)}
                          className={`py-2 px-1 rounded-xl text-center transition-colors cursor-pointer ${
                            day.isToday
                              ? 'bg-sky-50 border border-sky-200'
                              : selectedCalDay === day.dayOfWeek
                                ? 'bg-slate-100'
                                : 'bg-slate-50/70 hover:bg-slate-100/70'
                          }`}
                        >
                          <div className="text-[11.5px] font-semibold text-slate-700">
                            {day.shortLabel} {day.dateNumber}
                          </div>
                          {day.isToday && (
                            <span className="inline-block mt-1 px-2 py-0.5 rounded-full bg-slate-900 text-white text-[9.5px] font-semibold">
                              Aujourd&apos;hui
                            </span>
                          )}
                        </button>
                      ))}
                    </div>

                    {/* Créneaux horaires */}
                    <div className="space-y-1.5">
                      {TIMETABLE_SLOT_DEFS.map((def) => (
                        <div
                          key={def.slotIndex}
                          className="grid grid-cols-[54px_repeat(7,minmax(0,1fr))] gap-1.5 items-stretch"
                        >
                          <div className="flex flex-col justify-center pr-1 text-right">
                            <span className="text-[11px] font-semibold text-slate-500">
                              {def.shortHour}
                            </span>
                            <span className="text-[9.5px] text-slate-400">{def.label}</span>
                          </div>

                          {schoolWeek.map((day) => {
                            if (day.isWeekendRest) {
                              return def.slotIndex === 2 ? (
                                <div
                                  key={day.dayOfWeek}
                                  className="rounded-lg bg-slate-50/60 flex items-center justify-center text-[10.5px] text-slate-300 font-medium tracking-wider"
                                >
                                  Repos
                                </div>
                              ) : (
                                <div key={day.dayOfWeek} className="rounded-lg bg-slate-50/40 min-h-[42px]" />
                              );
                            }

                            const slot = slotsByKey.get(`${day.dayOfWeek}_${def.slotIndex}`);
                            const highlight = day.isToday || day.dayOfWeek === selectedCalDay;
                            if (!slot) {
                              return (
                                <div
                                  key={day.dayOfWeek}
                                  className={`rounded-xl min-h-[46px] border ${
                                    day.isToday
                                      ? 'bg-sky-50/35 border-sky-100'
                                      : 'bg-slate-50/50 border-slate-100/80'
                                  }`}
                                />
                              );
                            }

                            const tone = getTimetableBlockStyle(def.slotIndex, highlight);
                            return (
                              <div
                                key={day.dayOfWeek}
                                title={`${slot.subject_name ?? ''} (${def.timeRange})`}
                                className={`rounded-xl px-2 py-1.5 border ${tone.bg} ${tone.border} min-h-[46px] flex flex-col justify-between transition-transform hover:scale-[1.01]`}
                              >
                                <p className={`text-[11.5px] font-semibold leading-tight truncate ${tone.text}`}>
                                  {slot.subject_name || slot.subject_code || 'Cours'}
                                </p>
                                <p className={`text-[9.5px] truncate ${tone.sub}`}>
                                  {def.timeRange}
                                </p>
                              </div>
                            );
                          })}
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              ) : (
                /* Vue Jour */
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between text-[12.5px] text-slate-600 pb-1">
                    <span className="font-semibold text-slate-800">
                      {schoolWeek[selectedCalDay]?.fullLabel}{' '}
                      {schoolWeek[selectedCalDay]?.dateNumber}
                    </span>
                    <span className="text-slate-400">
                      {selectedDayCourses.length} créneau(x) planifié(s)
                    </span>
                  </div>
                  {TIMETABLE_SLOT_DEFS.map((def) => {
                    const slot = slotsByKey.get(`${selectedCalDay}_${def.slotIndex}`);
                    const tone = getTimetableBlockStyle(def.slotIndex, Boolean(slot));
                    return (
                      <div
                        key={def.slotIndex}
                        className={`flex items-center justify-between gap-3 px-4 py-2.5 rounded-xl border ${
                          slot ? `${tone.bg} ${tone.border}` : 'bg-slate-50 border-slate-100'
                        }`}
                      >
                        <div className="flex items-center gap-3 min-w-0">
                          <span className="text-[11.5px] font-mono font-semibold text-slate-600 w-24 shrink-0">
                            {def.label} · {def.shortHour}
                          </span>
                          <span className="text-[13px] font-semibold text-slate-900 truncate">
                            {slot ? slot.subject_name || slot.subject_code : 'Créneau libre'}
                          </span>
                        </div>
                        <span className="text-[11px] text-slate-500 shrink-0">{def.timeRange}</span>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>

            {/* Rangée inférieure : 3 cartes Bento */}
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              {/* Carte 1 : Calendrier & Prochains cours du jour */}
              <section className="bg-white rounded-2xl p-5 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)] flex flex-col justify-between">
                <div>
                  <h3 className="text-[14.5px] font-bold text-slate-900 mb-3">Calendrier</h3>
                  <div className="grid grid-cols-7 gap-1 text-center mb-4">
                    {schoolWeek.map((day) => {
                      const active = day.dayOfWeek === selectedCalDay;
                      const hasCourse = daysWithCourses.has(day.dayOfWeek);
                      return (
                        <button
                          key={day.dayOfWeek}
                          type="button"
                          onClick={() => setSelectedCalDay(day.dayOfWeek)}
                          className={`py-1.5 rounded-lg flex flex-col items-center justify-center transition-colors cursor-pointer ${
                            active
                              ? 'bg-slate-900 text-white'
                              : 'text-slate-600 hover:bg-slate-100'
                          }`}
                        >
                          <span className={`text-[9.5px] ${active ? 'text-slate-300' : 'text-slate-400'}`}>
                            {day.letterLabel}
                          </span>
                          <span className="text-[12px] font-semibold mt-0.5">
                            {day.dateNumber}
                          </span>
                          <span
                            className={`w-1 h-1 rounded-full mt-0.5 ${
                              hasCourse
                                ? active
                                  ? 'bg-cyan-300'
                                  : 'bg-cyan-500'
                                : 'bg-transparent'
                            }`}
                          />
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="space-y-2 border-t border-slate-100 pt-3">
                  {selectedDayCourses.length > 0 ? (
                    selectedDayCourses.slice(0, 2).map(({ def, slot }) => (
                      <div key={def.slotIndex} className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <p className="text-[12.5px] font-semibold text-slate-800 truncate">
                            {slot?.subject_name || slot?.subject_code}
                          </p>
                          <p className="text-[11px] text-slate-400 truncate">
                            {classesList.find((c) => c.id === selectedClassId)?.name ?? 'Classe'} ·{' '}
                            {def.shortHour}
                          </p>
                        </div>
                        <span className="px-2 py-0.5 rounded-full bg-slate-100 text-slate-600 text-[10.5px] font-medium shrink-0">
                          {def.label}
                        </span>
                      </div>
                    ))
                  ) : (
                    <p className="text-[12px] text-slate-400">
                      Aucun cours saisi ce {schoolWeek[selectedCalDay]?.fullLabel.toLowerCase()}.
                    </p>
                  )}
                </div>
              </section>

              {/* Carte 2 : Donut Répartition / Recouvrement */}
              <section className="bg-white rounded-2xl p-5 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)] flex flex-col justify-between min-w-0 overflow-hidden">
                <div className="flex items-start justify-between gap-x-3 gap-y-1.5 mb-2 flex-wrap">
                  <h3 className="text-[14.5px] font-bold text-slate-900 leading-tight min-w-0">
                    {donutMetric.title}
                  </h3>
                  <div className="text-[10.5px] text-slate-500 space-y-0.5 ml-auto">
                    <div className="flex items-center gap-1.5 whitespace-nowrap">
                      <span className="w-2 h-2 rounded-full bg-[#4dc9e0] shrink-0" />
                      <span>
                        {donutMetric.primaryLabel} {donutMetric.primaryPercent}%
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 whitespace-nowrap">
                      <span className="w-2 h-2 rounded-full bg-slate-200 shrink-0" />
                      <span>
                        {donutMetric.secondaryLabel} {donutMetric.secondaryPercent}%
                      </span>
                    </div>
                  </div>
                </div>

                <div className="my-2">
                  <DashboardDonut primaryPercent={donutMetric.primaryPercent} />
                </div>

                <p className="text-[11px] text-slate-400 text-center truncate">
                  {donutMetric.caption}
                </p>
              </section>

              {/* Carte 3 : Bibliothèque & Infos établissement */}
              <section className="bg-white rounded-2xl p-5 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)] flex flex-col justify-between">
                <div className="flex items-center justify-between gap-2 mb-3">
                  <h3 className="text-[14.5px] font-bold text-slate-900">Bibliothèque &amp; Infos</h3>
                  {canLibrary && (
                    <button
                      type="button"
                      onClick={() => navigate('/bibliotheque')}
                      className="px-2.5 py-0.5 rounded-full border border-slate-200 text-[11px] font-medium text-slate-600 hover:bg-slate-50 cursor-pointer"
                    >
                      Voir
                    </button>
                  )}
                </div>

                <div className="rounded-xl bg-slate-50 border border-slate-100 p-3.5 space-y-2 flex-1 flex flex-col justify-center">
                  <div className="flex items-center gap-2 text-rose-500">
                    <BookOpen size={16} />
                    <span className="text-[12px] font-semibold text-slate-800">
                      {librarySummary
                        ? `${librarySummary.total_books} livre(s) · ${librarySummary.available_copies} dispo.`
                        : `Périodes actives : ${activePeriodsCount}`}
                    </span>
                  </div>
                  <p className="text-[11.5px] text-slate-500 leading-relaxed">
                    {librarySummary
                      ? librarySummary.overdue_loans > 0
                        ? `${librarySummary.active_loans} prêt(s) en cours dont ${librarySummary.overdue_loans} en retard à suivre.`
                        : `${librarySummary.active_loans} prêt(s) en cours · ${librarySummary.pending_reservations} réservation(s).`
                      : `Poste ${deviceInfo?.name ?? 'local'} prêt (${deviceInfo?.platform ?? 'desktop'}).`}
                  </p>
                </div>
              </section>
            </div>
          </div>

          {/* Colonne latérale droite (4/12) */}
          <aside className="lg:col-span-4 bg-white rounded-2xl p-5 border border-slate-100 shadow-[0_2px_10px_rgba(15,23,42,0.03)] space-y-5">
            {/* Partie haute : Pédagogie & Cours */}
            <div>
              <h2 className="text-[15px] font-bold text-slate-900 mb-3.5">
                Pédagogie &amp; Structure
              </h2>
              <div className="space-y-2.5 text-[13px]">
                <div className="flex items-center gap-3">
                  <span className="w-9 text-[15px] font-bold text-slate-700 tabular-nums">
                    {classesList.length}
                  </span>
                  <span className="text-slate-600">Classes configurées</span>
                </div>
                <div className="flex items-center gap-3">
                  <span className="w-9 text-[15px] font-bold text-slate-700 tabular-nums">
                    {subjectsList.length}
                  </span>
                  <span className="text-slate-600">Matières au programme</span>
                </div>
                <div className="flex items-center gap-3">
                  <span className="w-9 text-[15px] font-bold text-slate-700 tabular-nums">
                    {classSubjects.length}
                  </span>
                  <span className="text-slate-600">Affectations classe-matière</span>
                </div>
                <div className="flex items-center gap-3">
                  <span className="w-9 text-[15px] font-bold text-emerald-600 tabular-nums">
                    {assignedTeachersCount}
                  </span>
                  <span className="text-slate-600">Cours avec enseignant</span>
                </div>
                <div className="flex items-center gap-3">
                  <span className="w-9 text-[15px] font-bold text-rose-500 tabular-nums">
                    {unassignedTeachersCount}
                  </span>
                  <span className="text-slate-600">Cours sans enseignant</span>
                </div>
              </div>
            </div>

            <div className="border-t border-slate-100 pt-4">
              <div className="flex items-center justify-between gap-2 mb-3">
                <h3 className="text-[15px] font-bold text-slate-900">Statut par classe</h3>
                {(canFinance || canManageClasses) && (
                  <button
                    type="button"
                    onClick={() =>
                      navigate(
                        canFinance && financeSummary?.by_class?.length ? '/finances' : '/classes',
                      )
                    }
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-full border border-slate-200 text-[11px] font-medium text-slate-600 hover:bg-slate-50 cursor-pointer"
                  >
                    Tout voir
                    <ChevronRight size={12} />
                  </button>
                )}
              </div>

              <div className="space-y-2.5 max-h-[340px] overflow-y-auto pr-0.5">
                {canFinance && financeSummary && financeSummary.by_class.length > 0 ? (
                  financeSummary.by_class.slice(0, 6).map((cls) => {
                    const pct =
                      cls.total_due > 0
                        ? Math.round((cls.total_paid / cls.total_due) * 100)
                        : 100;
                    const settled = cls.remaining_balance <= 0 && cls.total_due > 0;
                    return (
                      <div
                        key={cls.class_id ?? cls.class_name}
                        className="rounded-xl border border-slate-100 bg-slate-50/55 px-3.5 py-2.5 flex items-center justify-between gap-2.5"
                      >
                        <div className="min-w-0">
                          <p className="text-[13px] font-semibold text-slate-800 truncate">
                            {cls.class_name}
                          </p>
                          <p className="text-[11px] text-slate-400 truncate">
                            {cls.student_count} élève(s) · Reste{' '}
                            {formatCurrencyCompact(Math.max(0, cls.remaining_balance))}
                          </p>
                        </div>
                        <span
                          className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                            settled
                              ? 'bg-emerald-50 text-emerald-700'
                              : 'bg-amber-50 text-amber-700'
                          }`}
                        >
                          {settled ? 'Soldé' : `${pct}% payé`}
                        </span>
                      </div>
                    );
                  })
                ) : classesList.length > 0 ? (
                  classesList.slice(0, 6).map((cls) => {
                    const subCount = classSubjectCountByClassId.get(cls.id) ?? 0;
                    const ready = subCount > 0;
                    return (
                      <div
                        key={cls.id}
                        className="rounded-xl border border-slate-100 bg-slate-50/55 px-3.5 py-2.5 flex items-center justify-between gap-2.5"
                      >
                        <div className="min-w-0">
                          <p className="text-[13px] font-semibold text-slate-800 truncate">
                            {cls.name}
                          </p>
                          <p className="text-[11px] text-slate-400 truncate">
                            {cls.level || 'Classe'} · {subCount} matière(s)
                          </p>
                        </div>
                        <span
                          className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                            ready
                              ? 'bg-emerald-50 text-emerald-700'
                              : 'bg-amber-50 text-amber-700'
                          }`}
                        >
                          {ready ? 'Configurée' : 'À compléter'}
                        </span>
                      </div>
                    );
                  })
                ) : (
                  <p className="text-[12px] text-slate-400 italic py-4 text-center">
                    Aucune classe disponible pour l&apos;année active.
                  </p>
                )}
              </div>
            </div>
          </aside>
        </div>
      </div>
    </div>
  );
}
