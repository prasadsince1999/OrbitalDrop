import 'package:flutter/material.dart';

import 'data/repositories/sendme_repository.dart';
import 'data/services/credentials_store.dart';
import 'data/services/platform_bridge.dart';
import 'data/services/sendme_api_service.dart';
import 'ui/core/theme.dart';
import 'ui/features/home/view_models/sendme_view_model.dart';
import 'ui/features/home/views/sendme_home_screen.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final platform = PlatformBridge();
  final repository = SendMeRepository(
    api: SendMeApiService(),
    store: CredentialsStore(platformBridge: platform),
    platform: platform,
  );
  final viewModel = SendMeViewModel(repository: repository)..init();
  runApp(SendMeAndroidApp(viewModel: viewModel));
}

class SendMeAndroidApp extends StatelessWidget {
  const SendMeAndroidApp({super.key, required this.viewModel});

  final SendMeViewModel viewModel;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: viewModel,
      builder: (context, _) {
        return MaterialApp(
          title: 'OrbitalDrop',
          debugShowCheckedModeBanner: false,
          theme: buildSendMeTheme(dark: true),
          darkTheme: buildSendMeTheme(dark: true),
          themeMode: ThemeMode.dark,
          scrollBehavior: const _NoScrollbarBehavior(),
          home: SendMeHomeScreen(viewModel: viewModel),
        );
      },
    );
  }
}

class _NoScrollbarBehavior extends MaterialScrollBehavior {
  const _NoScrollbarBehavior();

  @override
  Widget buildScrollbar(
    BuildContext context,
    Widget child,
    ScrollableDetails details,
  ) {
    return child;
  }
}
