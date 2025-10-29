import os

if not os.path.exists('video'):
    os.makedirs('video')

if not os.path.exists('output'):
    os.makedirs('output')

def check_ffmpeg():
    if os.system('ffmpeg -version') != 0:
        print('FFmpeg not found. Please install FFmpeg first.')
        exit(1)

check_ffmpeg()

ignore_extension = [".nfo", ".jpg"]

def enumerate_in_out_files(path:str, out_path:str):
    for root, dirs, files in os.walk(path):
        for file in files:
            if os.path.isfile(os.path.join(root, file)):
                file_ = os.path.join(root, file)
                yield file_, ".".join(file_.replace(path, out_path).split('.')[:-1]) + '.mkv'

def should_ignore(file:str):
    for ext in ignore_extension:
        if file.endswith(ext):
            return True
    return False

for in_file, out_file in enumerate_in_out_files('video', 'output'):
    os.makedirs(os.path.dirname(out_file), exist_ok=True)
    if os.path.exists(out_file):
        print(f'Skipping {in_file}')
        continue
    if should_ignore(in_file):
        print(f'Skipping {in_file}')
        continue
    cmd = f"ffmpeg -y -i \"{in_file}\" -c:v libsvtav1 -crf 35 -preset 6 -c:a libmp3lame -aq 2 -c:s copy -map 0 -map -v -map V \"{out_file}\""
    print(cmd)
    if os.system(cmd) != 0:
        print(f'Error processing {in_file}')
        exit(1)
