// Puts the Rust version into BepInEx/plugins or takes it out again. Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
// Runs before the plugins are looked for, so no file is in use. The C# DLLs are moved aside, never changed and never deleted.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;

namespace TorRust
{
    internal sealed class Swap
    {
        private readonly string bepInEx, plugins, original, aside;
        private readonly Action<string> log;
        private readonly RustState state;
        private string Installed => Path.Combine(bepInEx, "rust", "installed.txt");

        private Swap(string bepInEx, string plugins, Action<string> log)
        {
            (this.bepInEx, this.plugins, this.log) = (bepInEx, plugins, log);
            original = Path.Combine(bepInEx, "rust", "original");
            aside = Path.Combine(bepInEx, "rust", "aside");
            state = new RustState(bepInEx);
        }

        /// <summary>Once per start of the game, before the plugins are loaded.</summary>
        public static void AtStart(string bepInEx, string plugins, Action<string> log) => new Swap(bepInEx, plugins, log).Run();

        /// <summary>"Enable Vanilla" in the Mod Manager: nothing runs but what comes with The Other Roles, in the original, and Forgotten Fixes, which then is
        /// only the Mod Manager in the main menu. "vanilla" in the state is what the player wants, "mode" what the plugins are now. All other DLLs wait in
        /// rust/aside, also those of mods that are none of ours.</summary>
        private bool Vanilla => state["vanilla"] == "on";
        private static readonly string[] Normal = { Base, "Reactor", "Mini.RegionInstall" };

        /// <summary>Mods that are here only in Rust, by their guid: out of the package for a new installation (rust/setup.txt, one per line, read once), or
        /// fetched in the Mod Manager (state "added").</summary>
        private HashSet<string> Added => new(state["added"].Split(',', StringSplitOptions.RemoveEmptyEntries));
        private void Setup()
        {
            string file = Path.Combine(bepInEx, "rust", "setup.txt");
            if (!File.Exists(file)) return;
            state["added"] = string.Join(",", Added.Union(Lines(file).Select(l => l.Trim()).Where(l => l != "")));
            (state["want"], state["vanilla"]) = ("rust", "");
            state.Save();
            File.Delete(file);
            log("new installation: " + state["added"]);
        }

        private void Run()
        {
            Setup();
            if (!state.Wanted && !state.Active && state["active"] != "switching") return;
            bool again = false;
            if (state["active"] == "switching") { log("the last change was broken off, taking it back"); Restore(); }
            else if (state.Active && state["start"] != "ok" && state["mode"] == "vanilla")
            {
                // Once may be a window that was closed early. Twice, or with a reason: all mods come back, or nobody could ever reach the button again.
                again = state["start"] != "again" && state["failed"] == "";
                log("the last start did not reach the main menu" + (again ? "" : ", vanilla ends"));
                if (!again) state["vanilla"] = "";
            }
            else if (state.Active && state["start"] != "ok")
            {
                // there has to be a C# version to go back to
                if (Added.Contains(Main)) log("the last start did not reach the main menu");
                else GiveUp(state["failed"] != "" ? state["failed"] : "start");
            }
            var package = state.Wanted ? RustPackage.Read(bepInEx) : null;
            if (state.Active && (!state.Wanted || package == null || !Intact(package))) Restore();
            if (!state.Wanted) { state.Save(); return; }
            if (Vanilla && !state.Active && !CanBeVanilla(package))
            {
                log("the normal The Other Roles is not here, the mods stay on");
                state["vanilla"] = "";
            }
            if (!state.Active)
            {
                string wrong = package == null ? "missing" : !package.Fits ? "bits" : package.Damaged() is string f ? "damaged " + f : null;
                if (wrong != null) { GiveUp(wrong); state.Save(); return; }
                try { Install(package); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { log(e.ToString()); GiveUp("files " + e.Message); state.Save(); return; }
            }
            state["start"] = again ? "again" : "begun";
            state["failed"] = "";
            state.Save();
            log(Vanilla ? "vanilla: The Other Roles as it is, and the Mod Manager in the main menu" : $"Rust version {package.Version} is active");
        }

        private void GiveUp(string why)
        {
            log($"the original mods stay active: {why}");
            if (state["active"] != "") Restore();
            (state["want"], state["failed"], state["start"], state["vanilla"]) = ("", why, "", "");
        }
        /// <summary>The DLL of the original is here, and this mod is in the package: without one of them nobody could switch back.</summary>
        private bool CanBeVanilla(RustPackage package)
        {
            var have = Plugins();
            return package != null && Chosen(package, have).Count == 1 && have.Any(h => h.Name == Base && !References(h.File).Contains(Host));
        }

        /// <summary>The files in plugins are the ones of this package, and it still is the same mods that change over.</summary>
        private bool Intact(RustPackage package)
        {
            var ours = Lines(Installed);
            // a loader of ours says nothing about what the player has: that is in C# in "original", or on the list of the added ones
            var before = Directory.Exists(original) ? Directory.GetFiles(original, "*.dll", SearchOption.AllDirectories).Select(AssemblyOf).ToHashSet() : new();
            var have = Plugins().Where(p => before.Contains(p.Name) || !ours.Contains(Path.GetRelativePath(plugins, p.File).Replace('\\', '/'))).ToList();
            var mods = Chosen(package, have);
            return (state["mode"] == "vanilla") == Vanilla && state["version"] == package.Version && state["mods"] == Versions(package, mods)
                && ours.All(f => File.Exists(At(f)) && (f == TorPack.File || package.Files.Any(i => i.Path == f && new FileInfo(At(f)).Length == i.Size)))
                && !have.Any(p => !ours.Contains(Path.GetRelativePath(plugins, p.File).Replace('\\', '/')) && mods.Any(m => m.Assembly == p.Name));
        }
        /// <summary>Every mod has a number of its own, and so have the shared files.</summary>
        private static string Versions(RustPackage package, List<RustPackage.Mod> mods) => string.Join(",", mods.Select(m => m.Guid + "=" + m.Version).Append("host=" + package.Host));

        /// <summary>What changes over: only what the player has in C# or got in Rust. The file may have any name.
        /// The Bare ones have no .NET classes any more in Rust: they stay as long as there is a C# mod that needs theirs. The Other Roles goes last, and it
        /// has to be the version ours was written after. Vanilla: this mod alone.</summary>
        private List<RustPackage.Mod> Chosen(RustPackage package, List<(string File, string Name)> have)
        {
            if (!Vanilla) state["tor_kept"] = "";
            var mods = package.Mods.Where(m => (!Vanilla || m.Guid == Main) && (have.Any(h => h.Name == m.Assembly) || Added.Contains(m.Guid))).ToList();
            foreach (string bare in Bare)
            {
                if (mods.Find(m => m.Assembly == bare) is not { } mod) continue;
                var need = have.Where(h => h.Name is not (null or Host) && mods.All(m => m.Assembly != h.Name) && Needs(h.File, bare)).Select(h => h.Name).ToList();
                string basis = mod.Basis.Split(' ')[0];
                string other = bare != Base ? null : have.Where(h => h.Name == Base && !References(h.File).Contains(Host)).Select(h => AssemblyName.GetAssemblyName(h.File).Version!.ToString(3)).FirstOrDefault(v => v != basis);
                if (need.Count == 0 && other == null) continue;
                log($"{mod.Name} stays in C#: " + (other != null ? $"it is version {other}, not {basis}" : "needed by " + string.Join(", ", need)));
                if (bare == Base) state["tor_kept"] = other ?? string.Join(", ", need);
                mods.Remove(mod);
            }
            if (mods.Find(m => m.Assembly == Base) is { } tor && StaysOriginal(mods, tor, have)) { log($"{tor.Name} stays in C#: " + (state["tor"] == "" ? "nobody else needs the mods here" : "chosen")); mods.Remove(tor); }
            return mods;
        }
        /// <summary>The Other Roles in C# or in Rust: everybody in a lobby needs the same one. "tor" in the state is what the player chose in the Mod Manager,
        /// "original" or "rust". Without a choice it stays the original while he only has mods that nobody else has to have: his friends may have nothing but
        /// the normal The Other Roles, and with ours in Rust he could not start a round with them.</summary>
        private bool StaysOriginal(List<RustPackage.Mod> mods, RustPackage.Mod tor, List<(string File, string Name)> have)
        {
            bool here = have.Any(h => h.Name == Base && !References(h.File).Contains(Host))
                || Directory.Exists(original) && Directory.GetFiles(original, "*.dll", SearchOption.AllDirectories).Any(f => AssemblyOf(f) == Base);
            return here && (state["tor"] == "original" || state["tor"] == "" && !Added.Contains(tor.Guid) && mods.Count > 1 && mods.All(m => m == tor || ForOne.Contains(m.Assembly)));
        }
        private static readonly string[] ForOne = { "HostFixPlugin", "UnknownsSmokescreen" };
        private const string Base = "TheOtherRoles", Host = "TorRustHost", Main = "com.tormod.usefultorstuff";
        private static readonly string[] Bare = { "UnknownsAtlas", Base };
        /// <summary>Built against it, or looks up one of its classes by name. The words after which mods share data are no classes.</summary>
        private static bool Needs(string file, string assembly) => References(file).Contains(assembly)
            || Texts(file).Any(t => t.StartsWith(assembly + ".", StringComparison.Ordinal) && !t.EndsWith(".dll") && !Shared.Contains(t[(assembly.Length + 1)..]));
        private static readonly string[] Shared = { "ActiveMap", "ActiveMapName", "UseSpots" };
        private List<(string File, string Name)> Plugins() => Directory.GetFiles(plugins, "*.dll", SearchOption.AllDirectories).Select(f => (f, AssemblyOf(f))).ToList();

        private string At(string path) => Path.Combine(plugins, path);
        private static string[] Lines(string file) => File.Exists(file) ? File.ReadAllLines(file) : Array.Empty<string>();

        private void Install(RustPackage package)
        {
            var have = Plugins();
            var mods = Chosen(package, have);
            var files = package.FilesFor(mods);
            state["active"] = "switching";
            state.Save();
            string pictures = have.FirstOrDefault(h => h.Name == Base && mods.Any(m => m.Assembly == Base)).File;
            File.WriteAllLines(Installed, files.Select(f => f.Path).Concat(pictures == null ? Array.Empty<string>() : new[] { TorPack.File }));
            if (pictures != null) TorPack.Write(pictures, At(TorPack.File));
            foreach (var (file, name) in have)
            {
                if (mods.Find(m => m.Assembly == name) is not { } mod)
                {
                    if (Vanilla && name != null && !Normal.Contains(name)) Move(file, Path.Combine(aside, Path.GetRelativePath(plugins, file)));
                    continue;
                }
                if (References(file).Contains(Host)) { File.Delete(file); state["added"] = string.Join(",", Added.Append(mod.Guid)); }   // put there by hand out of a package: nothing to go back to
                else Move(file, Path.Combine(original, Path.GetRelativePath(plugins, file)));
            }
            foreach (var f in files)
            {
                if (File.Exists(At(f.Path))) Move(At(f.Path), Path.Combine(original, f.Path));   // somebody else's file with the same name
                Directory.CreateDirectory(Path.GetDirectoryName(At(f.Path))!);
                File.Copy(Path.Combine(package.Folder, f.Path), At(f.Path));
            }
            (state["active"], state["version"], state["mods"], state["mode"]) = ("rust", package.Version, Versions(package, mods), Vanilla ? "vanilla" : "");
            log($"{mods.Count} mods changed over to Rust: {string.Join(", ", mods.Select(m => m.Name))}");
        }

        private void Restore()
        {
            var rust = Lines(Installed);
            foreach (string f in rust)
            {
                if (!File.Exists(At(f))) continue;
                // Put there by hand while Rust was active: that DLL is the player's wish and stays, the one from before is kept beside it.
                if (IsOurs(f)) File.Delete(At(f));
                else log($"{f} is not from the Rust version, it stays");
            }
            foreach (string from in new[] { original, aside }.Where(Directory.Exists))
                foreach (string file in Directory.GetFiles(from, "*", SearchOption.AllDirectories))
                {
                    string to = At(Path.GetRelativePath(from, file));
                    if (File.Exists(to)) Move(file, Path.Combine(bepInEx, "rust", "replaced", Path.GetRelativePath(from, file)));
                    else Move(file, to);
                }
            foreach (string folder in rust.Select(f => Path.GetDirectoryName(At(f))!).Distinct())
                if (Path.GetFullPath(folder) != Path.GetFullPath(plugins) && Directory.Exists(folder) && !Directory.EnumerateFileSystemEntries(folder).Any()) Directory.Delete(folder);
            File.Delete(Installed);
            (state["active"], state["version"], state["mods"], state["start"], state["mode"]) = ("", "", "", "", "");
            log("the original mods are back");
        }

        // The loader of a mod names TorRustHost, the C# mod does not. Native files and the host itself exist only in the Rust version.
        private bool IsOurs(string path)
        {
            if (path.Contains('/') || AssemblyOf(At(path)) is null or Host) return true;
            try { return References(At(path)).Contains(Host); }
            catch (BadImageFormatException) { return true; }
        }
        private static List<string> References(string file)
        {
            using var pe = new PEReader(File.OpenRead(file));
            var m = pe.GetMetadataReader();
            return m.AssemblyReferences.Select(r => m.GetString(m.GetAssemblyReference(r).Name)).ToList();
        }

        private static List<string> Texts(string file)
        {
            using var pe = new PEReader(File.OpenRead(file));
            var m = pe.GetMetadataReader();
            var res = new List<string>();
            for (var h = MetadataTokens.UserStringHandle(0); !(h = m.GetNextHandle(h)).IsNil;) res.Add(m.GetUserString(h));
            return res;
        }

        private static string AssemblyOf(string file)
        {
            try { return AssemblyName.GetAssemblyName(file).Name; }
            catch (Exception e) when (e is BadImageFormatException or IOException or UnauthorizedAccessException) { return null; }
        }
        private static void Move(string from, string to)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(to)!);
            if (File.Exists(to)) File.Move(to, $"{to}.{Guid.NewGuid():N}.old");
            File.Move(from, to);
        }
    }
}
