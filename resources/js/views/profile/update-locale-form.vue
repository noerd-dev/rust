<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import ActionMessage from '../../components/ui/ActionMessage.vue'
import Button from '../../components/ui/Button.vue'
import ProfileSelect from '../../components/profile/ProfileSelect.vue'

const screen = useScreen()
</script>

<template>
    <section>
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Locale') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __('Number, date and currency format for lists and forms. The interface language is a separate setting.') }}
            </p>
        </header>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('updateLocale')">
            <ProfileSelect name="formatLocale" :label="__('Locale')" :options="screen.state.locales" />

            <div class="flex items-center gap-4">
                <Button>{{ __('Save') }}</Button>

                <ActionMessage class="me-3" on="locale-updated">
                    {{ __('Saved.') }}
                </ActionMessage>
            </div>
        </form>
    </section>
</template>
