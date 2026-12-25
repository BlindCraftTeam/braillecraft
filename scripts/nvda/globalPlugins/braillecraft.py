# BrailleCraft NVDA add-on: the part that runs whatever program is in front.
#
# It does two things. It tells NVDA that the program file braillecraft-desktop.exe is served by the app module
# braillecraft_desktop (the file's name holds a hyphen, which a Python module name cannot), and it adds the
# BrailleCraft page to NVDA's settings, where the choices the BrailleCraft JAWS scripts keep in JAWS Quick Settings
# are made for NVDA.

import api
import appModuleHandler
import eventHandler
import globalPluginHandler
import gui
import wx
from gui.settingsDialogs import NVDASettingsDialog

from appModules import braillecraft_desktop


class GlobalPlugin(globalPluginHandler.GlobalPlugin):
	def __init__(self):
		super().__init__()
		appModuleHandler.registerExecutableWithAppModule("braillecraft-desktop", "braillecraft_desktop")
		wx.CallAfter(self._takeRunning)
		if braillecraft_desktop.SettingsPanel not in NVDASettingsDialog.categoryClasses:
			NVDASettingsDialog.categoryClasses.append(braillecraft_desktop.SettingsPanel)

	def _takeRunning(self):
		"""A BrailleCraft that was open before this add-on was loaded has NVDA's general app module: that one is dropped,
		and the focus looked at again."""
		table = appModuleHandler.runningTable
		stale = [
			pid for pid, mod in table.items()
			if mod.appName == "braillecraft-desktop" and not isinstance(mod, braillecraft_desktop.AppModule)]
		for pid in stale:
			table.pop(pid).terminate()
		if stale and getattr(api.getFocusObject(), "processID", None) in stale:
			focus = api.getDesktopObject().objectWithFocus()
			if focus:
				eventHandler.queueEvent("gainFocus", focus)

	def terminate(self):
		try:
			NVDASettingsDialog.categoryClasses.remove(braillecraft_desktop.SettingsPanel)
		except ValueError:
			pass
		try:
			appModuleHandler.unregisterExecutable("braillecraft-desktop")
		except Exception:
			pass
		super().terminate()
