import packageInfo from "../../package.json";

const DOCUMENTS = [
  { href: "https://github.com/marrionesa/uvrstem#readme", title: "README", description: "Project overview, features, and getting started." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/docs/BUILDING.md", title: "Build instructions", description: "Prerequisites and steps to build UVR Stem from source." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/docs/DEVELOPMENT.md", title: "Development notes", description: "Architecture, implemented capabilities, and known limits." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/docs/MODELS.md", title: "Models and compatibility", description: "Model catalog, runtime requirements, and compatibility notes." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/docs/MDX23C.md", title: "MDX23C / MDXC support", description: "Supported ONNX tensor contract and checkpoint export guidance." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/docs/RELEASE.md", title: "Release process", description: "Version alignment, CI checks, tags, and desktop release validation." },
  { href: "https://github.com/marrionesa/uvrstem/blob/dev/SECURITY.md", title: "Security policy", description: "Privacy behavior and vulnerability reporting guidance." },
];

export default function About() {
  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <header className="card space-y-2">
        <p className="text-xs font-semibold uppercase tracking-widest text-accent-teal">About</p>
        <h1 className="text-2xl font-semibold text-slate-100">UVR Stem <span className="text-base font-normal text-slate-400">v{packageInfo.version}</span></h1>
        <p className="text-sm leading-6 text-slate-300">
          A local desktop application for separating audio into vocal and instrumental stems. It combines a React and TypeScript interface, a Tauri desktop shell, and a native Rust audio engine.
        </p>
      </header>

      <section className="card space-y-3">
        <h2 className="text-lg font-semibold text-slate-100">Quick guide</h2>
        <ol className="list-decimal space-y-2 pl-5 text-sm leading-6 text-slate-300">
          <li>Select an audio file and an output folder.</li>
          <li>Choose a processing method and a compatible model. Download models from <a className="text-cyan-400 hover:underline" href="https://github.com/marrionesa/uvrstem/blob/dev/docs/MODELS.md" target="_blank" rel="noreferrer">Models &amp; downloads</a> if needed.</li>
          <li>Set the output format and processing options, then start processing.</li>
          <li>Follow progress and review completed jobs in Processing &amp; history.</li>
        </ol>
        <p className="text-xs leading-5 text-slate-500">Processing runs locally. Model files are stored on your device; check model publisher terms before use.</p>
      </section>

      <section className="space-y-3">
        <h2 className="text-lg font-semibold text-slate-100">Documentation</h2>
        <div className="grid gap-3 sm:grid-cols-2">
          {DOCUMENTS.map((document) => (
            <a key={document.title} className="card block space-y-1 transition-colors hover:border-cyan-700" href={document.href} target="_blank" rel="noreferrer">
              <h3 className="text-sm font-semibold text-cyan-400">{document.title}</h3>
              <p className="text-xs leading-5 text-slate-400">{document.description}</p>
            </a>
          ))}
        </div>
      </section>

      <footer className="text-xs text-slate-500">
        Source code and updates: <a className="text-cyan-400 hover:underline" href="https://github.com/marrionesa/uvrstem" target="_blank" rel="noreferrer">github.com/marrionesa/uvrstem</a>
      </footer>
    </div>
  );
}
