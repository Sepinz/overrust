using System.Diagnostics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using Deltin.Deltinteger;
using Deltin.Deltinteger.Parse;

// Headless driver for the released OSTW compiler (Deltinteger.dll), used by
// bench/run.py. OSTW's own CLI copies its output to the clipboard and waits
// for Enter, which cannot be benchmarked reliably, so this harness calls the
// public DeltinScript API instead. No OSTW source code is included here.
//
//   OstwHarness compile <in.del> <out.ow|->    one cold compile, writes output (- = stdout)
//   OstwHarness bench <in.del> <runs>          in-process: 1 cold + N warm, JSON on stdout
//   OstwHarness dump <TypeName>...             list public API of types (discovery)
//   OstwHarness settings <in.del>              compile once, print the effective ds.toml settings (JSON)
//   OstwHarness noop                           start .NET and exit (runtime start-up floor)
//   OstwHarness load                           start .NET, load OSTW's data files, exit (floor)
//
// OSTW's API does not read `ds.toml`. When OSTW_SETTINGS is set, the harness passes
// a DsTomlSettings object (the type behind ds.toml) whose public boolean properties are
// overridden by OSTW_SETTINGS, e.g. "OptimizeOutput=true,CompileMiscellaneousComments=false".
// Unset: OSTW's own default (no sourced settings).
internal static class Program
{
    private static string OstwDir = "";

    private static int Main(string[] args)
    {
        OstwDir = Environment.GetEnvironmentVariable("OSTW_DIR")
            ?? Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "ostw", "bin", "Release", "v3.5.0-win-x64"));
        AssemblyLoadContext.Default.Resolving += (ctx, name) =>
        {
            var p = Path.Combine(OstwDir, name.Name + ".dll");
            return File.Exists(p) ? ctx.LoadFromAssemblyPath(p) : null;
        };
        try
        {
            return Run(args);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("harness error: " + e);
            return 4;
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static int Run(string[] args)
    {
        if (args.Length >= 3 && args[0] == "compile") return Compile(args[1], args[2]);
        if (args.Length >= 3 && args[0] == "bench") return Bench(args[1], int.Parse(args[2]));
        if (args.Length >= 2 && args[0] == "dump") return Dump(args.Skip(1).ToArray());
        if (args.Length >= 1 && args[0] == "noop") return 0;
        if (args.Length >= 1 && args[0] == "load") { EnsureLoaded(); return 0; }
        if (args.Length >= 2 && args[0] == "settings") return Settings(args[1]);
        Console.Error.WriteLine("usage: OstwHarness compile <in> <out> | bench <in> <runs> | dump <types>");
        return 2;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void EnsureLoaded()
    {
        if (LoadData.IsLoaded) return;
        // OSTW resolves its data files (Elements.json, ...) relative to the
        // working directory/exe folder, so load from the OSTW folder.
        var cwd = Directory.GetCurrentDirectory();
        Directory.SetCurrentDirectory(OstwDir);
        try { LoadData.LoadFromFileSystem(); }
        finally { Directory.SetCurrentDirectory(cwd); }
    }

    private static (string code, int elements, Diagnostics diags) CompileOnce(string path)
    {
        var settings = MakeSettings(path);
        var ds = new DeltinScript(settings);
        return (ds.WorkshopCode, ds.ElementCount, settings.Diagnostics);
    }

    private static int Compile(string input, string output)
    {
        EnsureLoaded();
        var (code, _, diags) = CompileOnce(input);
        if (diags.ContainsErrors() || code == null)
        {
            Console.Error.WriteLine(diags.OutputDiagnostics());
            return 1;
        }
        if (output == "-") Console.Out.Write(code);
        else File.WriteAllText(output, code);
        return 0;
    }

    private static int Bench(string input, int runs)
    {
        var sw = Stopwatch.StartNew();
        EnsureLoaded();
        var loadMs = sw.Elapsed.TotalMilliseconds;
        sw.Restart();
        var (code, elements, diags) = CompileOnce(input);
        var coldMs = sw.Elapsed.TotalMilliseconds;
        if (diags.ContainsErrors())
        {
            Console.Error.WriteLine(diags.OutputDiagnostics());
            return 1;
        }
        var warm = new List<double>();
        for (int i = 0; i < runs; i++)
        {
            sw.Restart();
            CompileOnce(input);
            warm.Add(sw.Elapsed.TotalMilliseconds);
        }
        var inv = System.Globalization.CultureInfo.InvariantCulture;
        Console.WriteLine("{\"load_ms\":" + loadMs.ToString(inv) + ",\"cold_ms\":" + coldMs.ToString(inv)
            + ",\"warm_ms\":[" + string.Join(",", warm.Select(w => w.ToString(inv))) + "]"
            + ",\"self_reported_elements\":" + elements + ",\"bytes\":" + Encoding(code) + "}");
        return 0;
    }

    private static TranslateSettings MakeSettings(string path)
    {
        var uri = new Uri(Path.GetFullPath(path));
        var settings = new TranslateSettings(uri);
        var spec = Environment.GetEnvironmentVariable("OSTW_SETTINGS");
        if (string.IsNullOrEmpty(spec)) return settings;
        var toml = new Deltin.Deltinteger.Parse.Settings.DsTomlSettings();
        foreach (var kv in spec.Split(',', StringSplitOptions.RemoveEmptyEntries))
        {
            var parts = kv.Split('=');
            var prop = toml.GetType().GetProperty(parts[0].Trim())
                ?? throw new ArgumentException("unknown DsTomlSettings property " + parts[0]);
            prop.SetValue(toml, bool.Parse(parts[1].Trim()));
        }
        settings.SourcedSettings = new Deltin.Deltinteger.LanguageServer.Settings.SourcedSettings<Deltin.Deltinteger.Parse.Settings.DsTomlSettings>(uri, toml);
        return settings;
    }

    private static int Settings(string path)
    {
        EnsureLoaded();
        var settings = MakeSettings(path);
        var ds = new DeltinScript(settings);
        object t = settings.SourcedSettings;
        object? v = t.GetType().GetProperty("Settings")?.GetValue(t);
        if (v == null) { Console.WriteLine("{\"sourced\":null}"); return 0; }
        var parts = v.GetType().GetProperties()
            .Where(p => p.PropertyType == typeof(bool))
            .Select(p => "\"" + p.Name + "\":" + ((bool)p.GetValue(v)! ? "true" : "false"));
        Console.WriteLine("{\"source\":\"" + (t.GetType().GetProperty("Uri")?.GetValue(t)?.ToString() ?? "default").Replace("\\", "/") + "\"," + string.Join(",", parts) + "}");
        return 0;
    }

    private static int Encoding(string s) => System.Text.Encoding.UTF8.GetByteCount(s ?? "");

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static int Dump(string[] names)
    {
        var asm = typeof(DeltinScript).Assembly;
        Type[] types;
        try { types = asm.GetTypes(); }
        catch (ReflectionTypeLoadException e) { types = e.Types.Where(t => t != null).ToArray(); }
        foreach (var n in names)
        foreach (var t in types.Where(t => t.Name == n))
        {
            Console.WriteLine("=== " + t.FullName + (t.IsInterface ? " (interface)" : ""));
            foreach (var c in t.GetConstructors())
                Console.WriteLine("  ctor(" + string.Join(", ", c.GetParameters().Select(p => p.ParameterType.Name + " " + p.Name)) + ")");
            foreach (var m in t.GetMethods(BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly))
                Console.WriteLine("  m " + (m.IsStatic ? "static " : "") + m.Name + "(" + string.Join(", ", m.GetParameters().Select(p => p.ParameterType.Name)) + ") : " + m.ReturnType.Name);
            foreach (var p in t.GetProperties())
                Console.WriteLine("  p " + p.Name + " : " + p.PropertyType.Name);
        }
        return 0;
    }
}
