# A bright full-size window with one big button, to stand under Lyra's overlay.
# Every click on it is written to the file given.
param([string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object System.Windows.Forms.Form
$f.Text = 'Something underneath'
$f.WindowState = 'Maximized'
$b = New-Object System.Windows.Forms.Button
$b.Dock = 'Fill'
$b.BackColor = 'WhiteSmoke'
$b.Text = "A bright window under the lyrics"
$b.TextAlign = 'TopLeft'
$b.Font = New-Object System.Drawing.Font('Segoe UI', 14)
$b.Add_Click({ Add-Content $Out 'clicked' })
$f.Controls.Add($b)
[System.Windows.Forms.Application]::Run($f)
