param([string]$Text = "testing")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$bmp = New-Object System.Drawing.Bitmap 600, 60
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
$g.TextContrast = 2
$font = New-Object System.Drawing.Font("Segoe UI", ([single](11 * 0.75)), [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Point)
$format = [System.Drawing.StringFormat]::GenericTypographic
$format.FormatFlags = $format.FormatFlags -bor [System.Drawing.StringFormatFlags]::MeasureTrailingSpaces

$plain = $g.MeasureString($Text, $font, (New-Object System.Drawing.PointF 0,0), $format)
"MeasureString     : {0} x {1}" -f $plain.Width, $plain.Height

$format.SetMeasurableCharacterRanges(@([System.Drawing.CharacterRange]::new(0, $Text.Length)))
$regions = $g.MeasureCharacterRanges($Text, $font, (New-Object System.Drawing.RectangleF 0,-1,10000,40), $format)
$bounds = $regions[0].GetBounds($g)
"CharRanges bounds : {0},{1} {2}x{3}  right={4}" -f $bounds.X, $bounds.Y, $bounds.Width, $bounds.Height, $bounds.Right

$format.SetMeasurableCharacterRanges(@([System.Drawing.CharacterRange]::new(0, 1)))
$one = $g.MeasureCharacterRanges($Text, $font, (New-Object System.Drawing.RectangleF 0,-1,10000,40), $format)
"first char bounds : right=" + $one[0].GetBounds($g).Right

$g.Dispose(); $bmp.Dispose(); $font.Dispose()
