# Stands in for "another app" in trial.ps1: one text field that writes what is in it to a
# file, and fills the display when F11 is pressed.
param([string]$file)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form -Property @{ Text = 'field'; StartPosition = 'Manual'; Left = 20; Top = 420; Width = 420; Height = 260; KeyPreview = $true }
$field = New-Object System.Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill' }
$form.Controls.Add($field)
$field.add_TextChanged({ [IO.File]::WriteAllText($file, $field.Text) })
$form.add_KeyDown({ if ($_.KeyCode -eq 'F11') {
  if ($form.FormBorderStyle -eq 'None') { $form.WindowState = 'Normal'; $form.FormBorderStyle = 'Sizable' }
  else { $form.FormBorderStyle = 'None'; $form.WindowState = 'Maximized' }
} })
# Started without a console it would stay hidden too.
$form.add_Shown({ $form.WindowState = 'Minimized'; $form.WindowState = 'Normal'; $form.Activate(); $field.Focus() })
[System.Windows.Forms.Application]::Run($form)
