The text recognition models BrailleCraft reads scanned PDF pages with

text-detection.onnx   Ocrs text detection model
text-recognition.onnx Ocrs text recognition model

Author: Robert Knight (ocrs-models), trained on the HierText dataset.
Source: https://github.com/robertknight/ocrs (the models as ocrs publishes them,
https://ocrs-models.s3-accelerate.amazonaws.com/; model card
https://huggingface.co/robertknight/ocrs).
Licence: Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0),
LICENSE-CC-BY-SA-4.0.txt beside this file, https://creativecommons.org/licenses/by-sa/4.0/.
The files are unchanged; BrailleCraft checks each one's SHA-256 before using it:
text-detection.onnx   a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe
text-recognition.onnx 86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5
