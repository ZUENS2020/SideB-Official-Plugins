// Offline VST3 host only.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <userenv.h>
#include <cstdio>
#include <filesystem>
#include <sddl.h>
#pragma comment(lib,"ole32.lib")
#include <string>
#include <vector>
#include <algorithm>
#pragma comment(lib,"userenv.lib")
#pragma comment(lib,"advapi32.lib")
static int fail(const char* step){fprintf(stderr,"%s: %lu\n",step,GetLastError());return 126;}
int wmain(int argc,wchar_t** argv){
 if(argc!=4&&argc!=5)return 126;
 std::wstring type(argv[1]),id(argv[2]),exe(argv[3]);
 if(id.empty()||id.size()>40||id.find_first_not_of(L"abcdefghijklmnopqrstuvwxyz0123456789-")!=std::wstring::npos)return 126;
 if(type!=L"fx"||argc!=5)return 126;
 if(exe.find(L'"')!=std::wstring::npos||exe.size()<4||exe[1]!=L':')return 126;
 std::wstring cmd;
 SECURITY_CAPABILITIES caps{};
 std::wstring profile=L"SideB.Offline."+id;
 profile+=L"."+std::to_wstring(GetCurrentProcessId())+L"."+std::to_wstring(GetTickCount64());
 if(FAILED(CreateAppContainerProfile(profile.c_str(),L"Side B",L"Temporary VST3 host",nullptr,0,&caps.AppContainerSid)))return fail("profile");
 struct Cleanup{std::wstring name;~Cleanup(){DeleteAppContainerProfile(name.c_str());}} clean{profile};
 {
 namespace fs=std::filesystem;
 LPWSTR sid=nullptr,folder=nullptr;
 if(!ConvertSidToStringSidW(caps.AppContainerSid,&sid)||FAILED(GetAppContainerFolderPath(sid,&folder)))return fail("private folder");
 fs::path runtime=fs::path(folder)/L"LocalState";
 LocalFree(sid);CoTaskMemFree(folder);
 try {
 fs::create_directories(runtime);
 fs::copy_file(exe,runtime/L"side-b-fx.exe");fs::copy_file(argv[4],runtime/L"effect.vst3");
 exe=(runtime/L"side-b-fx.exe").wstring();cmd=L"\""+exe+L"\"";
 }catch(...){return fail("isolated runtime");}
 }
 SIZE_T bytes=0;
 InitializeProcThreadAttributeList(nullptr,2,0,&bytes);
 std::vector<unsigned char> buf(bytes);
 STARTUPINFOEXW si{};si.StartupInfo.cb=sizeof(si);
 si.lpAttributeList=reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(buf.data());
 if(!InitializeProcThreadAttributeList(si.lpAttributeList,2,0,&bytes))return fail("attributes");
 if(!UpdateProcThreadAttribute(si.lpAttributeList,0,PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,&caps,sizeof(caps),nullptr,nullptr))return fail("isolation");
 HANDLE handles[]={GetStdHandle(STD_INPUT_HANDLE),GetStdHandle(STD_OUTPUT_HANDLE),GetStdHandle(STD_ERROR_HANDLE)};
 for(auto h:handles)if(!SetHandleInformation(h,HANDLE_FLAG_INHERIT,HANDLE_FLAG_INHERIT))return fail("streams");
 si.StartupInfo.dwFlags=STARTF_USESTDHANDLES;
 si.StartupInfo.hStdInput=handles[0];si.StartupInfo.hStdOutput=handles[1];si.StartupInfo.hStdError=handles[2];
 if(!UpdateProcThreadAttribute(si.lpAttributeList,0,PROC_THREAD_ATTRIBUTE_HANDLE_LIST,handles,sizeof(handles),nullptr,nullptr))return fail("handles");
 HANDLE job=CreateJobObjectW(nullptr,nullptr);
 JOBOBJECT_EXTENDED_LIMIT_INFORMATION limit{};
 limit.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_ACTIVE_PROCESS|JOB_OBJECT_LIMIT_PROCESS_MEMORY;
 limit.BasicLimitInformation.ActiveProcessLimit=1;
 limit.ProcessMemoryLimit=256*1024*1024;
 if(!job||!SetInformationJobObject(job,JobObjectExtendedLimitInformation,&limit,sizeof(limit)))return fail("job");
 PROCESS_INFORMATION proc{};
 wchar_t dir[MAX_PATH]={};
 if(!GetWindowsDirectoryW(dir,MAX_PATH))return fail("windows");
 std::wstring env;
 for(auto key:{L"APPDATA",L"LOCALAPPDATA",L"ProgramData",L"ProgramFiles",L"SystemDrive",L"SystemRoot",L"TEMP",L"TMP",L"USERPROFILE",L"windir"}){wchar_t value[2048]={};auto n=GetEnvironmentVariableW(key,value,2048);if(n>0&&n<2048){env+=key;env+=L"=";env+=value;env.push_back(0);}}
 env.push_back(0);
 if(!CreateProcessW(exe.c_str(),cmd.data(),nullptr,nullptr,TRUE,CREATE_UNICODE_ENVIRONMENT|EXTENDED_STARTUPINFO_PRESENT|CREATE_NO_WINDOW|CREATE_SUSPENDED,env.data(),dir,&si.StartupInfo,&proc))return fail("create");
 HANDLE token=nullptr;DWORD isContainer=0,n=0;
 if(!OpenProcessToken(proc.hProcess,TOKEN_QUERY,&token)||!GetTokenInformation(token,TokenIsAppContainer,&isContainer,sizeof(isContainer),&n)||!isContainer||!AssignProcessToJobObject(job,proc.hProcess)){
 TerminateProcess(proc.hProcess,126);return fail("container verification");}
 CloseHandle(token);
 ResumeThread(proc.hThread);
 DWORD status=124;
 {
 while(WaitForSingleObject(proc.hProcess,500)==WAIT_TIMEOUT){DWORD available=0;
 if(!PeekNamedPipe(handles[0],nullptr,0,nullptr,&available,nullptr)&&GetLastError()==ERROR_BROKEN_PIPE)break;
 }
 if(WaitForSingleObject(proc.hProcess,500)==WAIT_OBJECT_0)GetExitCodeProcess(proc.hProcess,&status);
 }
 CloseHandle(job);CloseHandle(proc.hThread);CloseHandle(proc.hProcess);
 DeleteProcThreadAttributeList(si.lpAttributeList);
 FreeSid(caps.AppContainerSid);
 return static_cast<int>(status);
}
