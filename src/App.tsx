import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Blocks, Boxes, Download, FolderOpen, Gamepad2, HardDrive,
  Palette, Plus, Settings, SlidersHorizontal, Sparkles, Wrench
} from "lucide-react";

type Page = "home" | "instances" | "mods" | "appearance" | "settings";
type Instance = { id: number; name: string; version: string; loader: string; mods: number };
type MinecraftVersion = { id: string; kind: string; release_time: string };
type AddonEntry = { name: string; kind: string; size: number };
type ForgeVersion = { version: string; recommended: boolean };
type MinecraftAccount = { id: string; username: string; uuid: string };
type DeviceLogin = { device_code: string; user_code: string; verification_uri: string; message: string; expires_in: number; interval: number };

const defaults: Instance[] = [];

export default function App() {
  const [page, setPage] = useState<Page>("home");
  const [accent, setAccent] = useState("#5687f5");
  const [instances, setInstances] = useState(defaults);
  const [appInfo, setAppInfo] = useState("SUS Launcher • wersja 0.1.0");
  const [directory, setDirectory] = useState("Ładowanie...");
  const [minecraftVersions, setMinecraftVersions] = useState<MinecraftVersion[]>([]);
  const [versionsLoading, setVersionsLoading] = useState(false);
  const [versionsError, setVersionsError] = useState("");
  const [versionSearch, setVersionSearch] = useState("");
  const [profileName, setProfileName] = useState("Moja instalacja");
  const [playerName, setPlayerName] = useState("Player");
  const [addonType, setAddonType] = useState("mods");
  const [selectedProfile, setSelectedProfile] = useState("");
  const [profileAddons, setProfileAddons] = useState<AddonEntry[]>([]);
  const [addonsLoading, setAddonsLoading] = useState(false);
  const [forgeVersions, setForgeVersions] = useState<ForgeVersion[]>([]);
  const [selectedForge, setSelectedForge] = useState("");
  const [forgeLoading, setForgeLoading] = useState(false);
  const [installingVersion, setInstallingVersion] = useState("");
  const [installMessage, setInstallMessage] = useState("");
  const [accounts, setAccounts] = useState<MinecraftAccount[]>([]);
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [deviceLogin, setDeviceLogin] = useState<DeviceLogin | null>(null);
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountMessage, setAccountMessage] = useState("");
  const [javaStatus, setJavaStatus] = useState<{found:boolean;executable:string|null;source:string|null;version:string|null}>({found:false,executable:null,source:null,version:null});

  useEffect(() => {
    const saved = localStorage.getItem("sus-launcher-accent");
    if (saved && /^#[0-9a-fA-F]{6}$/.test(saved)) setAccent(saved);
  }, []);

  useEffect(() => {
    document.documentElement.style.setProperty("--accent", accent);
    localStorage.setItem("sus-launcher-accent", accent);
  }, [accent]);

  useEffect(() => {
    invoke<{name:string; version:string; platform:string}>("get_app_info")
      .then(info => setAppInfo(`${info.name} • wersja ${info.version}`))
      .catch(() => undefined);
    invoke<string>("get_instances_dir")
      .then(setDirectory)
      .catch(() => setDirectory("Dostępne po uruchomieniu aplikacji Tauri"));
  }, []);

  const loadInstalledProfiles = async () => {
    try {
      const profiles = await invoke<{name:string;version:string;loader:string}[]>("get_installed_profiles");
      setInstances(profiles.map((profile, index) => ({
        id: index + 1,
        name: profile.name,
        version: profile.version,
        loader: profile.loader,
        mods: 0
      })));
    } catch {
      // The launcher remains usable if profile discovery fails.
    }
  };

  const loadMinecraftVersions = async () => {
    setVersionsLoading(true);
    setVersionsError("");
    try {
      const versions = await invoke<MinecraftVersion[]>("get_minecraft_versions");
      setMinecraftVersions(versions);
    } catch (error) {
      setVersionsError(String(error));
    } finally {
      setVersionsLoading(false);
    }
  };

  useEffect(() => {
    loadMinecraftVersions();
    loadInstalledProfiles();
    loadAccounts();
    invoke<{found:boolean;executable:string|null;source:string|null;version:string|null}>("detect_java")
      .then(setJavaStatus).catch(() => undefined);
  }, []);

  const loadAccounts = async () => {
    try { setAccounts(await invoke<MinecraftAccount[]>("get_minecraft_accounts")); }
    catch (error) { setAccountMessage(String(error)); }
  };

  const startMicrosoftLogin = async () => {
    setAccountBusy(true); setAccountMessage("");
    try { setDeviceLogin(await invoke<DeviceLogin>("begin_microsoft_login")); }
    catch (error) { setAccountMessage(String(error)); }
    finally { setAccountBusy(false); }
  };

  const finishMicrosoftLogin = async () => {
    if (!deviceLogin) return;
    setAccountBusy(true); setAccountMessage("Oczekiwanie na potwierdzenie logowania Microsoft…");
    try {
      const account = await invoke<MinecraftAccount>("finish_microsoft_login", {
        deviceCode: deviceLogin.device_code, interval: deviceLogin.interval, expiresIn: deviceLogin.expires_in
      });
      setAccountMessage(`Dodano konto: ${account.username}`);
      setDeviceLogin(null);
      await loadAccounts();
    } catch (error) { setAccountMessage(String(error)); }
    finally { setAccountBusy(false); }
  };

  const removeAccount = async (id: string) => {
    if (!window.confirm("Usunąć to konto z launchera?")) return;
    try {
      setAccountMessage(await invoke<string>("remove_minecraft_account", { accountId: id }));
      await loadAccounts();
    } catch (error) { setAccountMessage(String(error)); }
  };

  const installVersion = async (versionId: string) => {
    setInstallingVersion(versionId);
    setInstallMessage("");
    try {
      const result = await invoke<string>("install_vanilla_profile", {
        versionId,
        profileName: profileName.trim()
      });
      setInstallMessage(result);
      await loadInstalledProfiles();
    } catch (error) {
      setInstallMessage(String(error));
    } finally {
      setInstallingVersion("");
    }
  };

  const launchInstance = async (name: string) => {
    setInstallMessage("");
    try {
      const result = await invoke<string>("launch_profile", { profileName: name, playerName, accountId: selectedAccountId || null });
      setInstallMessage(result);
    } catch (error) { setInstallMessage(String(error)); }
  };

  const deleteInstance = async (name: string) => {
    if (!window.confirm(`Usunąć instalację „${name}” wraz z jej plikami, światami i dodatkami?`)) return;
    try {
      const result = await invoke<string>("delete_profile", { profileName: name });
      setInstallMessage(result);
      if (selectedProfile === name) { setSelectedProfile(""); setProfileAddons([]); }
      await loadInstalledProfiles();
    } catch (error) { setInstallMessage(String(error)); }
  };

  const loadForgeVersions = async (profileName: string) => {
    const profile = instances.find(item => item.name === profileName);
    if (!profile || profile.loader !== "Vanilla") { setForgeVersions([]); setSelectedForge(""); return; }
    setForgeLoading(true);
    try {
      const versions = await invoke<ForgeVersion[]>("get_forge_versions", { minecraftVersion: profile.version });
      setForgeVersions(versions); setSelectedForge(versions[0]?.version || "");
    } catch (error) { setForgeVersions([]); setInstallMessage(String(error)); }
    finally { setForgeLoading(false); }
  };

  const installForge = async () => {
    if (!selectedProfile || !selectedForge) return;
    setForgeLoading(true); setInstallMessage("Instalowanie Forge…");
    try {
      const result = await invoke<string>("install_forge", { profileName: selectedProfile, forgeVersion: selectedForge });
      setInstallMessage(result); await loadInstalledProfiles();
    } catch (error) { setInstallMessage(String(error)); }
    finally { setForgeLoading(false); }
  };

  const loadProfileAddons = async (profileName: string) => {
    if (!profileName) { setProfileAddons([]); return; }
    setAddonsLoading(true);
    try { setProfileAddons(await invoke<AddonEntry[]>("get_profile_addons", { profileName })); }
    catch (error) { setInstallMessage(String(error)); }
    finally { setAddonsLoading(false); }
  };

  const removeAddon = async (name: string) => {
    if (!selectedProfile) return;
    try {
      const result = await invoke<string>("remove_profile_addon", { profileName: selectedProfile, addonName: name });
      setInstallMessage(result);
      await loadProfileAddons(selectedProfile);
    } catch (error) { setInstallMessage(String(error)); }
  };

  const importAddon = async () => {
    if (!selectedProfile) { setInstallMessage("Najpierw utwórz instalację Minecrafta."); return; }
    const filters = addonType === "mods" ? [{ name: "Pliki modów JAR", extensions: ["jar"] }] : [{ name: "Paczki ZIP", extensions: ["zip"] }];
    const selected = await open({ multiple: false, filters });
    if (!selected || Array.isArray(selected)) return;
    try {
      const result = await invoke<string>("import_addon", { profileName: selectedProfile, addonType, sourcePath: selected });
      setInstallMessage(result);
      await loadProfileAddons(selectedProfile);
    } catch (error) { setInstallMessage(String(error)); }
  };

  const addInstance = () => {
    // Nie twórz fałszywego profilu — przejdź do oficjalnej listy wersji.
    setPage("instances");
  };

  const nav = [
    { id: "home" as Page, label: "Start", icon: Gamepad2 },
    { id: "instances" as Page, label: "Instalacje", icon: Boxes },
    { id: "mods" as Page, label: "Mody i dodatki", icon: Blocks },
    { id: "appearance" as Page, label: "Wygląd", icon: Palette },
    { id: "settings" as Page, label: "Ustawienia", icon: Settings }
  ];

  return <div className="app-shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark">S</div><div><b>SUS Launcher</b><small>MINECRAFT JAVA</small></div></div>
      <div className="nav-label">MENU</div>
      <nav>{nav.map(item => {
        const Icon = item.icon;
        return <button key={item.id} className={`nav-item ${page === item.id ? "active" : ""}`} onClick={() => setPage(item.id)}>
          <Icon size={18}/><span>{item.label}</span>
        </button>;
      })}</nav>
      <div className="sidebar-bottom"><div className="online-dot"/> Gotowy do działania</div>
    </aside>

    <main className="main">
      <header className="topbar"><div className="breadcrumb">SUS Launcher <span>/</span> {nav.find(n => n.id === page)?.label}</div><div className="top-actions"><span className="version-pill">PREVIEW 0.1.0</span><button className="icon-button" onClick={() => setPage("settings")} aria-label="Ustawienia"><SlidersHorizontal size={18}/></button></div></header>
      {page === "home" && <section className="content">
        <div className="hero">
          <div className="hero-copy"><div className="eyebrow"><Sparkles size={14}/> TWOJE MINECRAFT. TWOJE ZASADY.</div><h1>Witaj w<br/><em>SUS Launcher.</em></h1><p>Jedno miejsce na wszystkie wersje, mody i własne konfiguracje Minecrafta.</p><button className="primary-button" onClick={() => setPage("instances")}><Gamepad2 size={17}/> Przejdź do instalacji</button></div>
          <div className="hero-art"><div className="cube cube-back"/><div className="cube cube-front"><Blocks size={76}/></div><div className="orbit orbit-one"/><div className="orbit orbit-two"/></div>
        </div>
        <div className="section-heading"><div><div className="eyebrow muted">TWOJA BIBLIOTEKA</div><h2>Ostatnie instalacje</h2></div><button className="text-button" onClick={() => setPage("instances")}>Wszystkie <span>→</span></button></div>
        <div className="instance-grid">{instances.slice(0, 3).map(instance => <InstanceCard key={instance.id} instance={instance} onClick={() => setPage("instances")}/>)}
          <button className="add-card" onClick={addInstance}><span className="add-circle"><Plus size={22}/></span><b>Dodaj instalację</b><small>Utwórz nowy profil gry</small></button>
        </div>
        <div className="info-strip"><div className="info-icon"><HardDrive size={19}/></div><div><b>Twoje instalacje będą oddzielone</b><p>Każdy profil otrzyma własne mody, shadery, resource packi i ustawienia.</p></div></div>
      </section>}

      {page === "instances" && <section className="content"><div className="page-heading"><div><div className="eyebrow muted">BIBLIOTEKA GRY</div><h1>Instalacje</h1><p>Zarządzaj osobnymi profilami Minecrafta.</p></div><button className="primary-button" onClick={addInstance}><Plus size={17}/> Nowa instalacja</button></div><div className="instance-list">{instances.map(instance => <div key={instance.id} style={{display:"flex",gap:10,alignItems:"center"}}><div style={{flex:1,minWidth:0}}><InstanceCard instance={instance} onClick={() => undefined}/></div><button className="primary-button" onClick={()=>launchInstance(instance.name)} disabled={instance.loader!=="Vanilla"}>Graj</button><button className="text-button" onClick={()=>deleteInstance(instance.name)}>Usuń</button></div>)}</div><div className="notice"><Wrench size={18}/><span>Wersje pochodzą z oficjalnego manifestu Mojang. Instalacja pobiera klienta, biblioteki, pliki natives i assety. Uruchamianie Vanilla w trybie offline lub z wybranym kontem Microsoft. Forge jest w trakcie dopracowywania.</span></div><div className="settings-card" style={{marginTop:24}}><div className="section-heading"><div><h2>Oficjalne wersje Minecrafta</h2><p>Wersje release i snapshot z serwerów Mojang.</p></div><button className="text-button" onClick={loadMinecraftVersions}>Odśwież ↻</button></div><input value={versionSearch} onChange={e=>setVersionSearch(e.target.value)} placeholder="Szukaj wersji, np. 1.20.1" style={{width:"100%",padding:12,margin:"12px 0",borderRadius:8,border:"1px solid var(--border, #333)",background:"var(--panel, #171717)",color:"inherit"}}/><input value={profileName} onChange={e=>setProfileName(e.target.value)} placeholder="Nazwa nowej instalacji" maxLength={48} style={{width:"100%",padding:12,margin:"0 0 12px",borderRadius:8,border:"1px solid var(--border, #333)",background:"var(--panel, #171717)",color:"inherit"}}/><select value={selectedAccountId} onChange={e=>setSelectedAccountId(e.target.value)} style={{width:"100%",padding:12,margin:"0 0 12px",borderRadius:8,border:"1px solid var(--border, #333)",background:"var(--panel, #171717)",color:"inherit"}}><option value="">Tryb offline — nick poniżej</option>{accounts.map(account=><option key={account.id} value={account.id}>{account.username} — Microsoft</option>)}</select>{!selectedAccountId && <input value={playerName} onChange={e=>setPlayerName(e.target.value)} placeholder="Nick gracza (tryb offline)" maxLength={16} style={{width:"100%",padding:12,margin:"0 0 12px",borderRadius:8,border:"1px solid var(--border, #333)",background:"var(--panel, #171717)",color:"inherit"}}/>}{installMessage && <p style={{color:installMessage.startsWith("Pobrano")?"#39c78a":"#e34b55",fontSize:12,overflowWrap:"anywhere"}}>{installMessage}</p>}{versionsLoading && <p>Pobieranie listy wersji...</p>}{versionsError && <p style={{color:"#e34b55"}}>{versionsError}</p>}{!versionsLoading && !versionsError && <div style={{maxHeight:360,overflowY:"auto",display:"grid",gridTemplateColumns:"repeat(auto-fill,minmax(210px,1fr))",gap:8}}>{minecraftVersions.filter(v=>v.id.toLowerCase().includes(versionSearch.toLowerCase())).map(v=><div key={v.id} style={{padding:10,border:"1px solid var(--border, #333)",borderRadius:8,display:"flex",alignItems:"center",justifyContent:"space-between",gap:8}}><div><b>{v.id}</b><small style={{display:"block",color:"#9297a5",marginTop:4}}>{v.kind==="release"?"Release":v.kind==="snapshot"?"Snapshot":v.kind}</small></div><button className="text-button" disabled={!!installingVersion || !profileName.trim()} onClick={()=>installVersion(v.id)}>{installingVersion===v.id?"Pobieranie…":"Pobierz"}</button></div>)}</div>}<p style={{fontSize:10,color:"#9297a5",marginTop:12}}>Pobieranie obejmuje klienta, biblioteki, pliki natives i assety. Uruchamianie Vanilla obsługuje tryb offline i zapisane konto Microsoft. Forge oraz automatyczna instalacja Javy wymagają dalszych testów.</p></div></section>}

      {page === "mods" && <section className="content"><div className="page-heading"><div><div className="eyebrow muted">ZAWARTOŚĆ GRY</div><h1>Mody i dodatki</h1><p>Dodawaj pliki bezpośrednio do wybranej instalacji.</p></div></div><div className="settings-card"><h3>Importuj dodatek</h3><label className="setting-row"><span>Instalacja</span><select value={selectedProfile} onChange={e=>{setSelectedProfile(e.target.value);loadProfileAddons(e.target.value);loadForgeVersions(e.target.value);}}><option value="">Wybierz instalację</option>{instances.map(i=><option key={i.id} value={i.name}>{i.name} — {i.version}</option>)}</select></label><label className="setting-row"><span>Typ dodatku</span><select value={addonType} onChange={e=>setAddonType(e.target.value)}><option value="mods">Mod (.jar)</option><option value="shaderpacks">Shaderpack (.zip)</option><option value="resourcepacks">Resource pack (.zip)</option></select></label><button className="primary-button" onClick={importAddon}><FolderOpen size={17}/> Wybierz plik i dodaj</button><div style={{marginTop:20,padding:16,border:"1px solid var(--border, #333)",borderRadius:10}}><h3>Instalacja Forge</h3><p style={{fontSize:12,color:"#9297a5"}}>Wybierz profil Vanilla i zainstaluj oficjalny Forge dla jego wersji Minecrafta.</p>{forgeLoading?<p>Ładowanie / instalowanie Forge…</p>:forgeVersions.length===0?<p style={{fontSize:12,color:"#9297a5"}}>Brak dostępnych wydań Forge dla wybranego profilu albo wybrano profil z innym loaderem.</p>:<><select value={selectedForge} onChange={e=>setSelectedForge(e.target.value)} style={{width:"100%",padding:10,margin:"8px 0",background:"var(--panel, #171717)",color:"inherit",border:"1px solid var(--border, #333)",borderRadius:8}}>{forgeVersions.map(v=><option key={v.version} value={v.version}>{v.version}{v.recommended?" — zalecana":""}</option>)}</select><button className="primary-button" onClick={installForge} disabled={forgeLoading}>Zainstaluj Forge</button></>}</div><div style={{marginTop:24}}><div className="section-heading"><div><h3>Zainstalowane dodatki</h3><p>Pliki przypisane do wybranej instalacji.</p></div><button className="text-button" onClick={()=>loadProfileAddons(selectedProfile)}>Odśwież ↻</button></div>{addonsLoading?<p>Wczytywanie dodatków…</p>:profileAddons.length===0?<p style={{color:"#9297a5"}}>Brak dodatków w tej instalacji.</p>:profileAddons.map(addon=><div key={addon.name} className="setting-row"><div style={{minWidth:0,flex:1}}><b>{addon.name}</b><small style={{display:"block",color:"#9297a5"}}>{addon.kind} • {(addon.size/1024/1024).toFixed(2)} MB</small></div><button className="text-button" onClick={()=>removeAddon(addon.name)}>Usuń</button></div>)}</div><p style={{fontSize:12,color:"#9297a5",marginTop:12}}>Mody wymagają Forge zgodnego z wersją Minecrafta. Samo skopiowanie pliku .jar do profilu Vanilla nie wystarczy.</p>{installMessage && <p style={{marginTop:12}}>{installMessage}</p>}</div></section>}

      {page === "appearance" && <section className="content"><div className="page-heading"><div><div className="eyebrow muted">PERSONALIZACJA</div><h1>Wygląd</h1><p>Wybierz kolor akcentu launchera.</p></div></div><div className="settings-card"><h3>Kolor motywu</h3><p>Zmiana koloru aktualizuje elementy interfejsu.</p><div className="swatches">{["#5687f5","#e34b55","#9b6cf6","#20ad83","#e5a13b","#e879b9"].map(color=><button key={color} className={`swatch ${accent===color?"selected":""}`} style={{background:color}} onClick={()=>setAccent(color)} aria-label={`Kolor ${color}`}/>)}</div><label className="color-input">Własny kolor HEX <input type="color" value={accent} onChange={e=>setAccent(e.target.value)}/><code>{accent.toUpperCase()}</code></label></div></section>}

      {page === "settings" && <section className="content"><div className="page-heading"><div><div className="eyebrow muted">KONFIGURACJA</div><h1>Ustawienia</h1><p>Informacje o aplikacji i lokalizacji danych.</p></div></div><div className="settings-card"><h3>Konta Minecraft</h3><p>Logowanie przez konto Microsoft. Konto musi posiadać Minecraft: Java Edition.</p>
        <button className="primary-button" onClick={startMicrosoftLogin} disabled={accountBusy}>Dodaj konto Microsoft</button>
        {deviceLogin && <div style={{marginTop:16,padding:14,border:"1px solid var(--border, #333)",borderRadius:10}}>
          <p>Otwórz <a href={deviceLogin.verification_uri} target="_blank" rel="noreferrer">{deviceLogin.verification_uri}</a> i wpisz kod:</p>
          <h2 style={{letterSpacing:3}}>{deviceLogin.user_code}</h2>
          <button className="text-button" onClick={()=>navigator.clipboard?.writeText(deviceLogin.user_code)}>Kopiuj kod</button>
          <button className="primary-button" onClick={finishMicrosoftLogin} disabled={accountBusy}>{accountBusy?"Oczekiwanie…":"Potwierdziłem logowanie"}</button>
          <button className="text-button" onClick={()=>setDeviceLogin(null)} disabled={accountBusy}>Anuluj</button>
        </div>}
        {accounts.map(account=><div className="setting-row" key={account.id}><div><b>{account.username}</b><small style={{display:"block",color:"#9297a5"}}>{account.uuid}</small></div><button className="text-button" onClick={()=>removeAccount(account.id)}>Usuń</button></div>)}
        {accounts.length===0 && <p style={{color:"#9297a5",marginTop:12}}>Nie dodano jeszcze kont.</p>}
        {accountMessage && <p style={{marginTop:12}}>{accountMessage}</p>}</div>
        <div className="settings-card"><h3>Informacje</h3><div className="setting-row"><span>Aplikacja</span><b>{appInfo}</b></div><div className="setting-row"><span>Katalog instalacji</span><code>{directory}</code></div><div className="setting-row"><span>System</span><b>Windows</b></div><div className="setting-row"><span>Java</span><b>{javaStatus.found ? `Wykryto (${javaStatus.source})` : "Nie wykryto"}</b></div>{javaStatus.version && <div className="setting-row"><span>Wersja Javy</span><code>{javaStatus.version}</code></div>}{javaStatus.executable && <div className="setting-row"><span>Plik Java</span><code>{javaStatus.executable}</code></div>}<p style={{fontSize:12,color:"#9297a5",marginTop:12}}>Uruchamianie Vanilla jest dostępne w trybie offline. Forge, logowanie Microsoft i automatyczna instalacja runtime pozostają do zrobienia.</p></div></section>}
    </main>
  </div>;
}

function InstanceCard({instance, onClick}:{instance:Instance;onClick:()=>void}) {
  return <button className="instance-card" onClick={onClick}><div className="instance-art"><div className="mini-cube"><Blocks size={31}/></div><span className="instance-version">{instance.version}</span></div><div className="instance-details"><b>{instance.name}</b><span>{instance.loader} <i/> {instance.mods} modów</span></div><div className="instance-arrow">→</div></button>;
}