// What the C# app makes of the same databases, damage, edits and signatures as core/src/bin/cli.rs: the two outputs
// must be the same text. Any change here belongs there too.
using System.Diagnostics;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using iPodCommander;

var o = new StringBuilder();
byte[] file = args[0] is "ipods" or "add" ? [] : File.ReadAllBytes(args[1]);
ulong a = args.Length > 2 && args[0] != "add" ? ulong.Parse(args[2]) : 0, n = args.Length > 3 && args[0] != "add" ? ulong.Parse(args[3]) : 0;
switch (args[0])
{
    case "dump": o.Append(Dump(ITunesDbReader.Read(file))); break;
    case "fuzz": Fuzz(); break;
    case "edits": Edits(); break;
    case "sign": Signatures(); break;
    case "bench": Bench(); break;
    case "ipods": Ipods(); break;
    case "add": Add(); break;
}
using (var stdout = Console.OpenStandardOutput()) stdout.Write(new UTF8Encoding(false).GetBytes(o.ToString()));

// These songs onto a folder like an iPod, never a drive: to see that both write the same about them.
void Add()
{
    if (Path.GetPathRoot(Path.GetFullPath(args[1])) == Path.GetFullPath(args[1])) throw new ArgumentException("a drive");
    var lib = IpodLibrary.Load(DeviceDetector.Build(args[1])!);
    foreach (string song in args[2..]) lib.AddFile(song);
    lib.Save();
}

// The system's name is not in Mixtape.Core but in the Windows app; run.py knows what it must be.
void Ipods()
{
    foreach (string root in Directory.GetDirectories(args[1]).Order(StringComparer.Ordinal))
    {
        string name = Path.GetFileName(root);
        var p = DeviceDetector.Build(root)?.Profile;
        if (p is null) { o.Append($"{name} no\n"); continue; }
        static string Text(string? s) => string.IsNullOrEmpty(s) ? "~" : s;
        string scheme = p.Scheme == ChecksumScheme.HashAB ? "HashAb" : p.Scheme.ToString();
        o.Append($"{name}|{p.Generation}|{Text(p.ModelName)}|{Text(p.IdentifiedBy)}|{Text(p.ModelNumber)}|{Text(p.SerialNumber)}|{Text(p.FirewireGuid)}|{scheme}|{p.Hash58Verified?.ToString().ToLowerInvariant() ?? "~"}\n");
    }
}

static string Digest(byte[] b) => Convert.ToHexString(SHA1.HashData(b), 0, 8).ToLowerInvariant();
static string DigestText(string s) => Digest(Encoding.UTF8.GetBytes(s));

static string Dump(ITunesDb lib)
{
    static string Escape(string s) => s.Replace("\\", "\\\\").Replace("\t", "\\t").Replace("\n", "\\n").Replace("\r", "\\r");
    static string Text(string? s) => s is null ? "~" : "=" + Escape(s);
    static string Time(DateTime? t) => t is null ? "~" : new DateTimeOffset(t.Value).ToUnixTimeSeconds().ToString();
    var o = new StringBuilder($"db\t{lib.Version}\t{lib.HeaderLength}\t{lib.PersistentId}\n");
    foreach (var w in lib.Warnings) o.Append($"w\t{Escape(w)}\n");
    foreach (var t in lib.Tracks)
    {
        o.Append($"t\t{t.UniqueId}\t{t.Dbid}");
        foreach (var s in new[] { t.Title, t.Artist, t.Album, t.AlbumArtist, t.Genre, t.Composer, t.Comment, t.FileTypeDescription, t.Location }) o.Append('\t').Append(Text(s));
        foreach (uint v in new[] { t.FileSize, t.LengthMs, t.TrackNumber, t.TotalTracks, t.DiscNumber, t.TotalDiscs, t.Year, t.Bitrate, t.SampleRate, t.PlayCount, t.Rating, t.MediaType }) o.Append('\t').Append(v);
        o.Append($"\t{Time(t.DateAdded)}\t{Time(t.LastPlayed)}\t{(t.HasLyrics ? 1 : 0)}\n");
    }
    foreach (var p in lib.Playlists)
        o.Append($"p\t{Escape(p.Name)}\t{p.PersistentId}\t{(p.IsMaster ? 1 : 0)}\t{(p.IsPodcast ? 1 : 0)}\t{p.SortOrder}\t{string.Join(",", p.TrackIds)}\n");
    return o.ToString();
}

void Fuzz()
{
    bool Low(byte b) => b is >= (byte)'a' and <= (byte)'z';
    var chunks = Enumerable.Range(0, file.Length - 4).Where(i => file[i] == 'm' && file[i + 1] == 'h' && Low(file[i + 2]) && Low(file[i + 3])).ToArray();
    for (ulong c = a; c < a + n; c++)
    {
        byte[] b = Damaged(file, chunks, new Dice(c));
        string shown, written;
        try { shown = DigestText(Dump(ITunesDbReader.Read(b))); } catch { shown = "E"; }
        try { written = Digest(RawDb.Parse(b).Serialize()); } catch { written = "E"; }
        // A chunk with no length at all: the C# app reads it over and over, the Rust one stops there and warns.
        bool stuck = Enumerable.Range(0, Math.Max(0, b.Length - 12)).Any(i => b[i] == 'm' && b[i + 1] == 'h' && Low(b[i + 2]) && Low(b[i + 3]) && BitConverter.ToUInt64(b, i + 4) == 0);
        o.Append($"{c} {shown} {written}{(stuck ? " zero-length" : "")}\n");
    }
}

static byte[] Damaged(byte[] good, int[] chunks, Dice d)
{
    byte[] b = (byte[])good.Clone();
    int times = 1 + d.Below(3);
    for (int m = 0; m < times; m++)
        switch (d.Below(10))
        {
            case <= 5:
                int at = chunks[d.Below(chunks.Length)]; at += new[] { 0, 4, 8, 12, 16, 20, 24, 28 }[d.Below(8)];
                int kind = d.Below(9); uint any = d.U32();
                if (at + 4 <= b.Length)
                {
                    uint old = BitConverter.ToUInt32(b, at);
                    BitConverter.TryWriteBytes(b.AsSpan(at), new[] { 0u, 1u, uint.MaxValue, 0x7FFFFFFFu, 0x80000000u, old + 1, old - 1, any % 4096, any }[kind]);
                }
                break;
            case 6 or 7:
                ulong where = d.Next(); byte value = (byte)d.Next();
                if (b.Length > 0) b[where % (ulong)b.Length] = value;
                break;
            case 8: { int len = d.Below(good.Length + 1); if (len < b.Length) Array.Resize(ref b, len); break; }
            default:
                int from = d.Below(good.Length), count = 1 + d.Below(64);
                for (int i = from; i < Math.Min(b.Length, from + count); i++) b[i] = 0;
                break;
        }
    return b;
}

void Edits()
{
    const string Long = "Egy nagyon hosszú cím, amely sehol sem fér ki, és amelyben ékezetes betűk is vannak: árvíztűrő tükörfúrógép";
    string[] texts = { "", "Dal", "Árvíztűrő tükörfúrógép", "日本語のタイトル", "🎧 mix", "Tab\tés\nsor", Long, "A Moment Apart" };
    string root = Directory.CreateTempSubdirectory("mixtape-compare-").FullName;
    var device = new IPodDevice { MountRoot = root, Profile = new DeviceProfile { Scheme = ChecksumScheme.None } };
    Directory.CreateDirectory(device.ITunesDir);
    var make = typeof(IpodLibrary).GetConstructors(BindingFlags.NonPublic | BindingFlags.Instance).Single();
    var db = RawDb.Parse(file);
    var d = new Dice(a);
    for (ulong i = 0; i < n; i++)
    {
        var lib = ITunesDbReader.Read(db.Serialize());
        int kind = d.Below(16);
        ulong song = d.Next(), listAt = d.Next(); int stray = d.Below(12);
        uint id = stray == 0 || lib.Tracks.Count == 0 ? 0xDEADBEEF : lib.Tracks[(int)(song % (ulong)lib.Tracks.Count)].UniqueId;
        var list = lib.Playlists.Count == 0 ? null : lib.Playlists[(int)(listAt % (ulong)lib.Playlists.Count)];
        ulong pid = stray == 1 ? 0 : list?.PersistentId ?? 0;
        bool done;
        switch (kind)
        {
            case 0 or 1:
            {
                var t = Enumerable.Range(0, 5).Select(_ => texts[d.Below(8)]).ToArray();
                var v = Enumerable.Range(0, 8).Select(_ => d.U32() % 90_000).ToArray();
                ulong dbid = d.Next(); uint added = d.U32() | 1;
                byte mp3 = (byte)d.Below(2); uint media = new uint[] { 1, 2, 0x20, 0x40, 0 }[d.Below(5)];
                bool lyrics = d.Below(2) == 1, cover = d.Below(2) == 1;
                uint fresh = db.MaxUniqueId() + 1;
                db.AddTrack(RawDb.BuildMhitChunk(new NewTrack
                {
                    UniqueId = fresh, Dbid = dbid, Title = t[0], Artist = t[1], Album = t[2], Genre = t[3], FileTypeDescription = t[4],
                    Location = ":iPod_Control:Music:F07:ÁBCD.mp3", FileSize = v[0], LengthMs = v[1], Bitrate = v[2], SampleRate = v[3] % 65_536,
                    Year = v[4], TrackNumber = v[5], TotalTracks = v[6], Type2 = mp3, MediaType = media, DateAdded = MacTime.ToDateTime(added), HasLyrics = lyrics,
                    HasArtwork = cover, MhiiLink = v[7], ArtworkSize = v[0],
                }), fresh);
                done = true; break;
            }
            case 2: done = db.RemoveTrack(id); break;
            case >= 3 and <= 6:
            {
                var t = new string?[7]; for (int k = 0; k < 7; k++) { string s = texts[d.Below(8)]; if (d.Below(3) == 0) t[k] = s; }
                var v = new uint?[7]; for (int k = 0; k < 7; k++) { uint x = d.U32() % 3000; if (d.Below(3) == 0) v[k] = x; }
                done = db.EditTrack(id, new TrackEdit
                {
                    Title = t[0], Artist = t[1], Album = t[2], AlbumArtist = t[3], Genre = t[4], Composer = t[5], Comment = t[6],
                    Year = v[0], TrackNumber = v[1], TotalTracks = v[2], DiscNumber = v[3], TotalDiscs = v[4], PlayCount = v[5], Rating = (byte?)(v[6] % 6 * 20),
                });
                break;
            }
            case 7: { uint image = d.U32(), size = d.U32(); done = db.SetTrackArtwork(id, image, size); break; }
            case 8: { uint size = d.U32(); if (size % 5 == 0) db.ClearAllTrackArtwork(); done = db.SetTrackLyrics(id, size % 3 == 0 ? 0 : size); break; }
            case 9:
            {
                string name = texts[d.Below(8)]; ulong mine = d.Next() | 1;
                ulong random = db.CreatePlaylist(name);   // its own is random: ours in its place
                foreach (var p in db.Datasets.Where(s => s.Playlists is not null).SelectMany(s => s.Playlists!))
                    if (p.Prefix.Length >= 0x24 && RawDb.ReadU64(p.Prefix, 0x1C) == random) BitConverter.TryWriteBytes(p.Prefix.AsSpan(0x1C), mine);
                done = true; break;
            }
            case 10: done = db.RenamePlaylist(pid, texts[d.Below(8)]); break;
            case 11 or 12:
            {
                int many = d.Below(20); var ids = new List<uint>();
                for (int k = 0; k < many; k++) ids.Add(lib.Tracks.Count == 0 ? 7 : lib.Tracks[d.Below(lib.Tracks.Count)].UniqueId);
                done = kind == 11 ? db.AddTracksToPlaylist(pid, ids) : db.SetPlaylistTracks(pid, ids); break;
            }
            case 13:
            {
                var ids = list?.TrackIds.ToList() ?? new();
                for (int k = ids.Count - 1; k >= 1; k--) { int j = d.Below(k + 1); (ids[k], ids[j]) = (ids[j], ids[k]); }
                ids = ids.Take(ids.Count - ids.Count / 5).ToList();
                done = d.Below(3) > 0 ? db.ReorderPlaylist(pid, ids) : db.RemoveTracksFromPlaylist(pid, ids.Take(3).ToHashSet()); break;
            }
            case 14: done = d.Below(4) == 0 && db.RemovePlaylist(pid); break;
            default:
            {
                int many = db.TrackCount + (stray == 2 ? 1 : 0);
                var b = new MemoryStream(); var w = new BinaryWriter(b);
                w.Write("mhdp"u8); w.Write(0x60); w.Write(0x1C); w.Write(many); w.Write(new byte[0x50]);
                for (int k = 0; k < many; k++)
                {
                    int p = d.Below(4), plays = d.Below(5), r = d.Below(6), stars = d.Below(5);
                    w.Write(p == 0 ? plays : 0); w.Write(0L); w.Write(r == 0 ? stars * 20 : 0); w.Write(new byte[12]);
                }
                File.WriteAllBytes(Path.Combine(device.ITunesDir, "Play Counts"), b.ToArray());
                var whole = (IpodLibrary)make.Invoke(new object[] { device, db, lib });
                int changed = PlayCounts.Apply(whole);
                o.Append($"  shown {changed} {DigestText(Dump(whole.View))}\n");
                done = PlayCounts.FoldIntoRaw(whole) is not null; break;
            }
        }
        byte[] bytes = db.Serialize();
        o.Append($"{i} {kind} {(done ? 1 : 0)} {bytes.Length} {Digest(bytes)}\n");
    }
    o.Append(DigestText(Dump(ITunesDbReader.Read(db.Serialize())))).Append('\n');
    Directory.Delete(root, true);
}

void Signatures()
{
    static string Known(bool? k) => k is null ? "None" : k.Value ? "Some(true)" : "Some(false)";
    for (ulong c = a; c < a + n; c++)
    {
        string guid = (new Dice(c).Next() & (c % 4 == 0 ? 0xFFFF00FFFFFFFFFF : ulong.MaxValue)).ToString("X16");
        byte[] b = (byte[])file.Clone();
        ChecksumWriter.Apply(b, ChecksumScheme.Hash58, guid);
        string known = Known(ChecksumWriter.VerifyHash58(b, guid));
        b[0x200] ^= 1;
        o.Append($"{guid} {Digest(b)} {known} {Known(ChecksumWriter.VerifyHash58(b, guid))}\n");
    }
}

void Bench()
{
    var db = RawDb.Parse(file);
    uint id = db.MaxUniqueId();
    while ((ulong)db.TrackCount < a)
    {
        id++;
        db.AddTrack(RawDb.BuildMhitChunk(new NewTrack { UniqueId = id, Dbid = id, Title = $"Song {id}", Artist = "Artist", Album = "Album", Genre = "Rock", FileTypeDescription = "MPEG audio file", Location = ":iPod_Control:Music:F07:ABCD.mp3", DateAdded = MacTime.ToDateTime(1), Type2 = 0 }), id);
    }
    byte[] data = db.Serialize();
    var t = Stopwatch.StartNew(); int songs = ITunesDbReader.Read(data).Tracks.Count; double first = t.Elapsed.TotalMilliseconds;
    var times = new[] { new List<double>(), new List<double>(), new List<double>() };
    for (int i = 0; i < 15; i++)
    {
        t.Restart(); ITunesDbReader.Read(data); times[0].Add(t.Elapsed.TotalMilliseconds);
        t.Restart(); var raw = RawDb.Parse(data); times[1].Add(t.Elapsed.TotalMilliseconds);
        t.Restart(); raw.Serialize(); times[2].Add(t.Elapsed.TotalMilliseconds);
    }
    foreach (var l in times) l.Sort();
    o.Append(FormattableString.Invariant($"{songs} songs, {data.Length} bytes: first read {first:F2} ms, read {times[0][7]:F2} ms, open for editing {times[1][7]:F2} ms, write {times[2][7]:F2} ms\n"));
}

sealed class Dice(ulong seed)
{
    private ulong _s = seed;
    public ulong Next()
    {
        _s += 0x9E3779B97F4A7C15;
        ulong z = (_s ^ (_s >> 30)) * 0xBF58476D1CE4E5B9;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
        return z ^ (z >> 31);
    }
    public int Below(int n) => (int)(Next() % (ulong)n);
    public uint U32() => (uint)Next();
}
