import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Gamepad2, ShieldCheck, LogIn, LoaderCircle, ExternalLink, Copy, Check } from "lucide-react";

type Account = { id: string; username: string; uuid: string };
type DeviceLogin = { device_code: string; user_code: string; verification_uri: string; message: string; expires_in: number; interval: number };
type Version = { id: string; kind: string; release_time: string; url: string };

export default function App() {
  const [account, setAccount] = useState<Account | null>(null);
  const [login, setLogin] = useState<DeviceLogin | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("Zaloguj się na konto Microsoft, aby uruchomić Minecraft.");
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    invoke<Account[]>("get_minecraft_accounts")
      .then(items => { if (items.length) setAccount(items[0]); })
      .catch(() => undefined);
  }, []);

  async function signIn() {
    setBusy(true); setError(""); setStatus("Łączenie z Microsoft...");
    try {
      const code = await invoke<DeviceLogin>("begin_microsoft_login");
      setLogin(code);
      setStatus("Otwórz stronę Microsoft i wpisz wyświetlony kod. Czekam na potwierdzenie...");
      const signedIn = await invoke<Account>("finish_microsoft_login", {
        deviceCode: code.device_code, interval: code.interval, expiresIn: code.expires_in
      });
      setAccount(signedIn); setLogin(null);
      setStatus(`Zalogowano jako ${signedIn.username}. Możesz uruchomić grę.`);
    } catch (e) {
      setLogin(null); setError(String(e)); setStatus("Logowanie nie powiodło się.");
    } finally { setBusy(false); }
  }

  async function launch() {
    if (!account) return;
    setBusy(true); setError(""); setStatus("Sprawdzam Minecraft i przygotowuję grę...");
    try {
      const versions = await invoke<Version[]>("get_minecraft_versions");
      const latest = versions.find(v => v.kind === "release");
      if (!latest) throw new Error("Nie znaleziono najnowszej wersji Minecraft Java.");
      setStatus(`Pobieram Minecraft ${latest.id}. Przy pierwszym uruchomieniu może to potrwać.`);
      await invoke("install_vanilla_profile", { versionId: latest.id, profileName: "SUS Client" });
      setStatus("Uruchamiam Minecraft...");
      const result = await invoke<string>("launch_profile", {
        profileName: "SUS Client", playerName: "", accountId: account.id
      });
      setStatus(result);
    } catch (e) {
      setError(String(e)); setStatus("Nie udało się uruchomić Minecrafta.");
    } finally { setBusy(false); }
  }

  async function openVerificationPage() {
    if (!login) return;
    try { await invoke("open_verification_url", { url: login.verification_uri }); }
    catch (e) { setError("Nie udało się otworzyć strony Microsoft: " + String(e)); }
  }

  async function copyCode() {
    if (!login) return;
    try { await navigator.clipboard.writeText(login.user_code); setCopied(true); setTimeout(() => setCopied(false), 1800); }
    catch { setError("Nie udało się skopiować kodu. Zaznacz go i skopiuj ręcznie."); }
  }

  return <main className="screen">
    <div className="glow glow-one"/><div className="glow glow-two"/>
    <section className="client">
      <header className="brand"><div className="brand-icon"><Gamepad2 size={25}/></div><div><span>SUS</span> CLIENT</div><small>MINECRAFT JAVA</small></header>
      <div className="hero">
        <div className="eyebrow"><span/> YOUR GAME STARTS HERE</div>
        <h1>Wskakuj<br/><em>do gry.</em></h1>
        <p>Jedno logowanie. Jeden przycisk. Minecraft.</p>
      </div>
      <div className="account-panel">
        {account ? <div className="account-row"><div className="avatar">{account.username.slice(0,1).toUpperCase()}</div><div className="account-copy"><small>ZALOGOWANO JAKO</small><b>{account.username}</b></div><ShieldCheck className="verified" size={21}/></div>
        : <div className="login-intro"><div className="login-icon"><LogIn size={20}/></div><div><b>Połącz konto Microsoft</b><small>Wymagane konto z Minecraft: Java Edition.</small></div></div>}
        {login && <div className="device-code"><small>KOD LOGOWANIA MICROSOFT</small><div className="code-line"><strong>{login.user_code}</strong><button onClick={copyCode} aria-label="Kopiuj kod">{copied?<Check size={17}/>:<Copy size={17}/>}</button></div><button className="verification-link" onClick={openVerificationPage}>Otwórz stronę logowania <ExternalLink size={13}/></button><p>Wpisz kod na stronie Microsoft. Nie zamykaj tego okna.</p></div>}
        {!account && !login && <button className="secondary-button" disabled={busy} onClick={signIn}><LogIn size={17}/> Zaloguj przez Microsoft</button>}
        {account && <button className="play-button" disabled={busy} onClick={launch}>{busy?<LoaderCircle className="spin" size={19}/>:<Gamepad2 size={19}/>} {busy?"CHWILA...":"GRAJ"}</button>}
      </div>
      <div className="status"><span className={error?"status-dot bad":"status-dot"}/><p>{status}</p></div>
      {error && <div className="error">{error}</div>}
      <footer><span>SUS CLIENT <i>0.1.0</i></span><span>NOT AN OFFICIAL MOJANG PRODUCT</span></footer>
    </section>
  </main>;
}
