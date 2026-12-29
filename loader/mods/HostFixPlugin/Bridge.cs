// What is only sensible in .NET: looking through other mods by reflection. TOR - Forgotten Fixes may be there in C#, in Rust or not
// at all, so its types are looked up by name. Called from native/hosttools.dll. Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using BepInEx.Unity.IL2CPP;
using TheOtherRoles;

namespace HostFixPlugin;

/// <summary>Other mods find the owner of an option through static fields.</summary>
public static class LobbySizeLimit { public static CustomOption OptionLimit; }

public static class Bridge
{
    private const BindingFlags Static = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
    private static readonly Lazy<Assembly> mod = new(() => AppDomain.CurrentDomain.GetAssemblies().FirstOrDefault(a => a.GetName().Name == "UsefulTORStuff"));
    private static Type Find(string name) => mod.Value?.GetType("UsefulTORStuff." + name);
    private static object Call(string type, string method, params object[] args) =>
        Find(type)?.GetMethods(Static).FirstOrDefault(m => m.Name == method && m.GetParameters().Length == args.Length)?.Invoke(null, args);

    public static bool Loaded() => mod.Value != null;
    /// <summary>That build still has the presets and the web page itself.</summary>
    public static bool Old() => IL2CPPChainloader.Instance.Plugins.TryGetValue("com.tormod.usefultorstuff", out var info) && info?.Instance != null
        && new[] { "SettingsPresets", "WebConfig" }.Any(t => info.Instance.GetType().Assembly.GetType("UsefulTORStuff." + t) != null);
    public static bool HasMod(int client) => Find("UsefulVersionHandshake")?.GetField("playerVersions", Static)?.GetValue(null) is not IDictionary d || d.Contains(client);
    public static string Mismatch() => Call("UsefulVersionHandshake", "BuildMismatchMessage") as string ?? "";
    public static void ClosePanel(string type)
    {
        var t = Find(type);
        var open = t?.GetProperty("Instance", Static)?.GetValue(null);
        if (open != null) t.GetMethod("Close", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic, null, Type.EmptyTypes, null)?.Invoke(open, null);
    }
    /// <summary>-1: no Forgotten Fixes, or it cannot do it</summary>
    public static int SendPaced(string ids)
    {
        var wanted = ids.Split(',').Select(int.Parse).ToHashSet();
        IEnumerable<CustomOption> list = CustomOption.options.Where(o => o != null && wanted.Contains(o.id)).ToList();
        return Call("PacedOptionSync", "SendPaced", list) is int n ? n : -1;
    }
    private static PropertyInfo sending;
    public static bool Sending() => (sending ??= Find("PacedOptionSync")?.GetProperty("Sending", Static))?.GetValue(null) is true;
    public static bool QueueFullSync()
    {
        var m = Find("PacedOptionSync")?.GetMethod("QueueFullSync", Static, null, Type.EmptyTypes, null);
        m?.Invoke(null, null);
        return m != null;
    }
    public static void BindTitle(CustomOption option, string key) => Call("UTSLocalization", "BindOptionTitle", option, key);
    public static bool HasConnections() => Find("ConnectionLight") != null;
    /// <summary>One line per player: name, level, median, worst, lost, asked, drops, tabs between them</summary>
    public static string Connections()
    {
        if (Call("ConnectionLight", "Rows") is not IEnumerable rows) return "";
        return string.Join('\n', rows.Cast<object>().Select(r => string.Join('\t', new[] { "Name", "Level", "Median", "Worst", "Lost", "Asked", "Drops" }
            .Select(f => (r.GetType().GetField(f)?.GetValue(r)?.ToString() ?? "").Replace('\t', ' ').Replace('\n', ' ')))));
    }

    /// <summary>Whose option is it: "id:group" with commas between. -1 The Other Roles, then one number per mod; options no mod keeps in a
    /// static field are not in the list.</summary>
    public static string Groups()
    {
        var groups = new Dictionary<int, int>();
        foreach (var f in typeof(CustomOptionHolder).GetFields(Static))
            if (f.FieldType == typeof(CustomOption) && f.GetValue(null) is CustomOption o) groups[o.id] = -1;
        int next = 0;
        foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().OrderBy(a => a.FullName))
        {
            if (asm == typeof(CustomOption).Assembly) continue;
            try
            {
                if (!asm.GetReferencedAssemblies().Any(a => a.Name == "TheOtherRoles")) continue;
                int before = groups.Count;
                foreach (var t in Types(asm)) foreach (var f in Fields(t)) if (CanHold(f.FieldType)) Harvest(Value(f), 0, id => groups.TryAdd(id, next));
                if (groups.Count > before) next++;
            }
            catch (Exception) { }
        }
        return string.Join(',', groups.Select(g => g.Key + ":" + g.Value));
    }
    private static IEnumerable<Type> Types(Assembly a) { try { return a.GetTypes(); } catch (ReflectionTypeLoadException e) { return e.Types.Where(t => t != null); } }
    private static FieldInfo[] Fields(Type t) { try { return t.GetFields(Static); } catch (Exception) { return Array.Empty<FieldInfo>(); } }
    private static object Value(FieldInfo f) { try { return f.GetValue(null); } catch (Exception) { return null; } }
    private static bool CanHold(Type t) => t == typeof(CustomOption) || (t.IsArray ? t.GetElementType() == typeof(CustomOption) : t.IsGenericType && t.GetGenericArguments().Contains(typeof(CustomOption)));
    private static void Harvest(object v, int depth, Action<int> add)
    {
        if (v == null || depth > 2 || ReferenceEquals(v, CustomOption.options)) return;
        if (v is CustomOption o) add(o.id);
        else if (v is IDictionary d) foreach (var x in d.Values) Harvest(x, depth + 1, add);
        else if (v is not string && v is IEnumerable e) foreach (var x in e) Harvest(x, depth + 1, add);
    }
}
