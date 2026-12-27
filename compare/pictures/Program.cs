// The same as `mixtape-cli pictures`, see there: <a folder like an iPod> photos|songs add <width>x<height>…
// | delete <number>… | list
using System.Drawing;
using System.Drawing.Imaging;
using iPodCommander;

string root = Path.GetFullPath(args[0]);
if (Path.GetPathRoot(root) == root) throw new ArgumentException("a drive");
var device = DeviceDetector.Build(root)!;
bool photos = args[1] == "photos";
var lib = photos ? PhotoLibrary.Load(device) : null;
var art = photos ? null : ArtworkLibrary.Load(device);
switch (args[2])
{
    case "add":
        string songs = Directory.CreateTempSubdirectory("mixtape-covers-").FullName;
        int n = 0;
        foreach (string size in args[3..])
        {
            var side = size.Split('x').Select(int.Parse).ToArray();
            using var picture = new Bitmap(side[0], side[1], PixelFormat.Format24bppRgb);
            using (var g = Graphics.FromImage(picture)) g.Clear(Color.FromArgb(200, 100, 50));
            if (photos) { lib!.AddPhoto(picture, side[0] * 1000 + side[1]); continue; }
            string folder = Path.Combine(songs, (++n).ToString());
            Directory.CreateDirectory(folder);
            picture.Save(Path.Combine(folder, "cover.png"), ImageFormat.Png);
            var staged = art!.Stage((ulong)(side[0] * 1000 + side[1]), Path.Combine(folder, "a.mp3")) ?? throw new Exception("no cover");
            Console.WriteLine($"{staged.MhiiId} {staged.Size}");
        }
        Directory.Delete(songs, true);
        break;
    case "delete": lib!.DeletePhotos(args[3..].Select(uint.Parse)); break;
    case "list":
        if (photos)
            foreach (var p in lib!.Photos) Console.WriteLine($"{p.ImageId}: {string.Join(" ", p.Thumbs.Select(t => $"{t.IthmbFileName}@{t.Offset}+{t.Size} {t.HPad},{t.VPad}-{t.ImageWidth},{t.ImageHeight}"))}");
        else
            foreach (var p in art!.Model.Items) Console.WriteLine($"{p.Id}: {string.Join(" ", p.Thumbs.Select(t => $"F{t.FormatId}_{t.FileIndex}.ithmb@{t.Offset}+{t.Size} {t.HPad},{t.VPad}-{t.Width},{t.Height}"))}");
        foreach (var w in photos ? lib!.Model.Warnings : art!.Model.Warnings) Console.WriteLine($"warning: {w}");
        return;
}
if (photos) lib!.Save(); else art!.Commit();
